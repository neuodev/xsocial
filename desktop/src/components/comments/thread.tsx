import {
	ago,
	type CursorPage,
	Editable,
	Markdown,
	More,
	type OverflowAction,
	OverflowMenu,
	SendButton,
	Skeleton,
	TextEditor,
} from "@xsocial/ui";
import { Pencil, Trash2 } from "lucide-react";
import {
	type FormEvent,
	type MouseEvent,
	type ReactNode,
	startTransition,
	useOptimistic,
	useState,
} from "react";

import { api, type Member, toastFailure } from "@/api";
import type { Topic } from "@/changes";
import {
	type Entry,
	type Opening,
	pendingSaid,
	type Said,
	type Spoken,
	spokenOver,
	type ThingEvent,
	timeline,
} from "@/components/comments/timeline";
import { Unavailable } from "@/components/common/unavailable";
import { StatusIcon } from "@/components/issues/icons";
import { memberOf, nameOf, type Team } from "@/components/issues/people";
import { MemberAvatar } from "@/components/org/avatar";
import type { Loaded } from "@/hooks/command";
import { type Pages, usePages } from "@/hooks/pages";

// A thing's activity at the foot of its page (an issue's, an idea's), Linear's: what happened to
// it (made, and an issue's started, closed: timeline.ts) as quiet lines, and between them by time
// its threads, each a card, Linear's: the comment opening it, its text under its writer and how
// long ago; after a hairline its replies, each one's text set in under its writer's name, an
// inset hairline between them; and after another, at the card's foot, the box to reply in it. A
// comment's "…" (on hover) edits it, for its writer, and deletes it, for its writer or an admin
// (an opener taking its replies). Under them, the box to open a thread, lifted a step off the
// page as the agent's is. Both send with ⌘↵ or their arrow. What it is on says what it is
// (`noun`), what happened to it (`events`), and how its comments are read and written (`talk`).
//
//   Activity
//     (j) jane created the issue · 15 days ago
//   ┌──────────────────────────────────────────────────────┐
//   │ (o) omar  6 days ago  (edited)                   (…) │
//   │ Start with why, then how.                            │
//   │ ──────────────────────────────────────────────────── │
//   │ (j) jane  5 days ago                                 │
//   │     Agreed, and a picture?                           │
//   │     ──────────────────────────────────────────────── │
//   │ (o) omar  4 days ago                                 │
//   │     Two, then.                                       │
//   │ ──────────────────────────────────────────────────── │
//   │ (j) Leave a reply…                               (↑) │
//   └──────────────────────────────────────────────────────┘
//     (●) Completed · 2 days ago
//   ┌──────────────────────────────────────────────────────┐
//   │ Leave a comment…                                     │
//   │                                                  (↑) │
//   └──────────────────────────────────────────────────────┘
export function Thread({
	noun,
	events,
	talk,
	team,
}: {
	// What it is on, as an event says it: "issue" ("jane created the issue"), "idea".
	noun: string;
	events: ThingEvent[];
	talk: Talk;
	team: Team;
}) {
	const [comments, more, reload] = usePages(talk.comments, `comments:${talk.key}`, {
		id: (comment) => comment.id,
		topics: talk.topics,
	});
	const [spoken, speak] = useOptimistic<Spoken[], Spoken>([], (was, one) => [...was, one]);
	const saying = sayingOf({ talk, me: team.me, speak, reload });
	return (
		<section aria-label="Activity" className="flex flex-col gap-3 border-hairline border-t pt-4">
			<h3 className="text-label-sm text-ink">Activity</h3>
			<Entries
				noun={noun}
				events={events}
				comments={withSpoken(comments, spoken)}
				talk={saying}
				team={team}
				onMore={more}
			/>
			<Box talk={saying} />
		</section>
	);
}

// The threads loaded, with what was just said or deleted over them (timeline.ts, `spokenOver`).
function withSpoken(
	comments: Loaded<Pages<Opening>>,
	spoken: readonly Spoken[],
): Loaded<Pages<Opening>> {
	if (comments.state !== "ready") return comments;
	return {
		...comments,
		data: { ...comments.data, items: spokenOver(comments.data.items, spoken) },
	};
}

// `talk`, its comments written and deleted optimistically: each shows (or leaves) at once, the
// server is asked, then the threads load again (`reload`), which shows the comment as kept, or
// puts back what was refused (a toast says why). `comment` settles with whether it was kept, as
// soon as the server answers, so a refused one's text goes back into its box.
function sayingOf({
	talk,
	me,
	speak,
	reload,
}: {
	talk: Talk;
	me: string | null;
	speak: (spoken: Spoken) => void;
	reload: () => Promise<void>;
}): Talk {
	// Shows `spoken` at once (when there is something to show), asks the server, then holds it
	// until the threads load again; settles with whether the server did it.
	const optimistic = (spoken: Spoken | null, ask: () => Promise<unknown>) =>
		new Promise<boolean>((settled) => {
			startTransition(async () => {
				if (spoken !== null) speak(spoken);
				const done = await toastFailure(ask());
				settled(done);
				await reload();
			});
		});
	return {
		...talk,
		comment: (said) => optimistic(saidBy(said, me), () => talk.comment(said)),
		remove: (id) => optimistic({ kind: "gone", id }, () => talk.remove(id)),
	};
}

// A comment just written, as it shows at once: by the member asking; nothing to show while who
// they are is still unknown (it shows with the reload).
function saidBy(said: { body: string; replyTo: string | null }, me: string | null): Spoken | null {
	if (me === null) return null;
	return { kind: "said", said: pendingSaid({ ...said, by: me, at: Date.now() }) };
}

// How a thing's comments are read and written: an issue's, an idea's (`issueTalk`, `ideaTalk`).
export type Talk = {
	// Names its thread, so another thing's loads afresh: "issue:<id>".
	key: string;
	/**
	 * What its comments change with, as topics: an issue's, ["issues"]; an idea's, ["ideas"]. A
	 * comment on either is told as both (packages/core's `topics_of`), so one is enough.
	 */
	topics: readonly Topic[];
	// A page of its threads, oldest first, each with its replies.
	comments: (from: string | null) => Promise<CursorPage<Opening>>;
	// Opens a thread, or replies in one (`replyTo`, the comment opening it).
	comment: (said: { body: string; replyTo: string | null }) => Promise<unknown>;
	edit: (said: { id: string; body: string }) => Promise<unknown>;
	remove: (id: string) => Promise<unknown>;
};

// An issue's comments.
export function issueTalk(id: string): Talk {
	return {
		key: `issue:${id}`,
		topics: ["issues"],
		comments: (from) => api.issueComments(id, from),
		comment: ({ body, replyTo }) => api.commentOnIssue({ key: id, body, replyTo }),
		edit: (said) => api.editIssueComment(said),
		remove: (comment) => api.removeIssueComment(comment),
	};
}

// An idea's comments.
export function ideaTalk(id: string): Talk {
	return {
		key: `idea:${id}`,
		topics: ["ideas"],
		comments: (from) => api.ideaComments(id, from),
		comment: ({ body, replyTo }) => api.commentOnIdea({ id, body, replyTo }),
		edit: (said) => api.editIdeaComment(said),
		remove: (comment) => api.removeIdeaComment(comment),
	};
}

function Entries({
	noun,
	events,
	comments,
	talk,
	team,
	onMore,
}: {
	noun: string;
	events: ThingEvent[];
	comments: Loaded<Pages<Opening>>;
	talk: Talk;
	team: Team;
	onMore: (from: string) => void;
}) {
	if (comments.state === "loading") return <EntriesSkeleton />;
	if (comments.state === "failed") return <Unavailable what="the comments" />;
	const now = Date.now();
	const entries = timeline({
		events,
		comments: comments.data.items,
		more: comments.data.next !== null,
	});
	return (
		<ol className="flex flex-col gap-2">
			{entries.map((entry) => (
				<EntryLine key={entry.key} entry={entry} noun={noun} talk={talk} team={team} now={now} />
			))}
			<More next={comments.data.next} onMore={onMore}>
				<CardSkeleton />
			</More>
		</ol>
	);
}

function EntryLine({
	entry,
	noun,
	talk,
	team,
	now,
}: {
	entry: Entry;
	noun: string;
	talk: Talk;
	team: Team;
	now: number;
}) {
	if (entry.kind === "event") {
		return <EventLine event={entry.event} noun={noun} team={team} now={now} />;
	}
	return <ThreadCard thread={entry.comment} talk={talk} team={team} now={now} />;
}

// A thread, a card: the comment opening it, its replies, oldest first, and the box to reply.
function ThreadCard({
	thread,
	talk,
	team,
	now,
}: {
	thread: Opening;
	talk: Talk;
	team: Team;
	now: number;
}) {
	return (
		<li className="flex flex-col rounded-md border border-hairline bg-hairline-soft/50">
			<Comment comment={thread} talk={talk} team={team} now={now} indented={false} />
			<Replies replies={thread.replies} talk={talk} team={team} now={now} />
			<ReplyBox replyTo={thread.id} talk={talk} team={team} />
		</li>
	);
}

// The replies, after a hairline across the card, each one's text set in, an inset hairline
// before each but the first; nothing for none.
function Replies({
	replies,
	talk,
	team,
	now,
}: {
	replies: readonly Said[];
	talk: Talk;
	team: Team;
	now: number;
}) {
	if (replies.length === 0) return null;
	return (
		<div className="flex flex-col border-hairline border-t">
			{replies.map((reply, at) => (
				<div key={reply.id}>
					<Inset shown={at > 0} />
					<Comment comment={reply} talk={talk} team={team} now={now} indented />
				</div>
			))}
		</div>
	);
}

// The hairline between two replies, from where their text starts (the card's 16px and the
// writer's 24px: 40px) to the card's edge.
function Inset({ shown }: { shown: boolean }) {
	if (!shown) return null;
	return <div aria-hidden="true" className="ms-10 border-hairline border-t" />;
}

// What happened, a quiet line set in as far as a card's writer, its mark where their initial is:
// "(j) jane created the issue · 15 days ago", "(●) Completed · 6 days ago".
function EventLine({
	event,
	noun,
	team,
	now,
}: {
	event: ThingEvent;
	noun: string;
	team: Team;
	now: number;
}) {
	return (
		<li className="flex min-h-6 items-center gap-2 px-3 text-body-sm text-mute">
			<Slot>
				<EventMark event={event} team={team} />
			</Slot>
			<span>
				<EventText event={event} noun={noun} team={team} /> · {ago(event.at, now)}
			</span>
		</li>
	);
}

// The mark before an event: who made it, or the status it reached.
function EventMark({ event, team }: { event: ThingEvent; team: Team }) {
	if (event.what === "created") {
		return <MemberAvatar member={memberOf(team.members, event.by)} size="xs" />;
	}
	if (event.what === "started") return <StatusIcon status="in-progress" />;
	if (event.what === "completed") return <StatusIcon status="done" />;
	return <StatusIcon status="canceled" />;
}

// What an event says: "jane created the issue", "Started", "Completed", "Canceled".
function EventText({ event, noun, team }: { event: ThingEvent; noun: string; team: Team }) {
	if (event.what === "created") {
		return (
			<>
				<Name member={memberOf(team.members, event.by)} /> created the {noun}
			</>
		);
	}
	if (event.what === "started") return "Started";
	if (event.what === "completed") return "Completed";
	return "Canceled";
}

// A 16px square for a line's mark, so a 14px status icon sits where a 16px initial does.
function Slot({ children }: { children: ReactNode }) {
	return <span className="flex size-4 shrink-0 items-center justify-center">{children}</span>;
}

// A member's name, set off from the line around it.
function Name({ member }: { member: Member | null }) {
	return <span className="font-medium text-ink">{nameOf(member)}</span>;
}

// One comment of a thread, Linear's: its writer's initial and name, how long ago, its "…" at the
// end, then its text under them, set in under the name for a reply (`indented`); editing, a
// field in its place.
function Comment({
	comment,
	talk,
	team,
	now,
	indented,
}: {
	comment: Said;
	talk: Talk;
	team: Team;
	now: number;
	indented: boolean;
}) {
	const [editing, setEditing] = useState(false);
	const writer = memberOf(team.members, comment.createdBy);
	const actions = actionsOf({
		comment,
		talk,
		mine: comment.createdBy === team.me,
		admin: isAdmin(team, team.me),
		onEdit: () => setEditing(true),
	});
	return (
		<div className="group/comment flex flex-col gap-1.5 px-4 py-3">
			<div className="flex min-h-6 items-center gap-2 text-body-sm text-mute">
				<Slot>
					<MemberAvatar member={writer} size="xs" />
				</Slot>
				<span className="text-label-sm text-ink">{nameOf(writer)}</span>
				<span>{ago(comment.createdAt, now)}</span>
				<Edited comment={comment} />
				<span className="-me-1 ms-auto opacity-0 transition-opacity group-focus-within/comment:opacity-100 group-hover/comment:opacity-100 has-data-popup-open:opacity-100">
					<OverflowMenu label="Comment actions" actions={actions} />
				</span>
			</div>
			<div className={indentOf(indented)}>
				<Text comment={comment} talk={talk} editing={editing} onDone={() => setEditing(false)} />
			</div>
		</div>
	);
}

// A reply's text starts under its writer's name: the initial's 16px and the gap's 8px.
function indentOf(indented: boolean): string {
	if (indented) return "ps-6";
	return "";
}

// Whether the member `id` is one of the org's admins.
function isAdmin(team: Team, id: string | null): boolean {
	const member = memberOf(team.members, id);
	if (member === null) return false;
	return member.role === "admin";
}

// "(edited)", once it was.
function Edited({ comment }: { comment: Said }) {
	if (comment.updatedAt <= comment.createdAt) return null;
	return <span>(edited)</span>;
}

// What its "…" offers: edit and delete for its writer, delete for an admin, nothing for anyone
// else (who sees no "…").
function actionsOf({
	comment,
	talk,
	mine,
	admin,
	onEdit,
}: {
	comment: Said;
	talk: Talk;
	mine: boolean;
	admin: boolean;
	onEdit: () => void;
}): OverflowAction[] {
	const edit: OverflowAction = {
		label: "Edit",
		icon: <Pencil aria-hidden="true" />,
		onClick: onEdit,
	};
	const remove: OverflowAction = {
		label: "Delete",
		icon: <Trash2 aria-hidden="true" />,
		danger: true,
		onClick: () => talk.remove(comment.id),
	};
	if (mine) return [edit, remove];
	if (admin) return [remove];
	return [];
}

// The comment's text as markdown, or, editing, a field over it saved as it is left (⌘↵ too).
function Text({
	comment,
	talk,
	editing,
	onDone,
}: {
	comment: Said;
	talk: Talk;
	editing: boolean;
	onDone: () => void;
}) {
	if (editing) {
		return (
			<Editable
				value={comment.body}
				label="The comment"
				format="markdown"
				focusOnMount
				save={(body) => toastFailure(talk.edit({ id: comment.id, body }))}
				onDone={onDone}
			/>
		);
	}
	return <Markdown text={comment.body} openLink={(url) => toastFailure(api.openLink(url))} />;
}

// What is being written in a box, and sending it: opening a thread, or in reply in the thread
// `replyTo` opens; ⌘↵ in the text sends it too. Optimistic: the box clears and the comment shows
// in its thread at once (`Thread`'s `sayingOf`); refused, its text comes back into the box.
function useWriting(talk: Talk, replyTo: string | null) {
	const [body, setBody] = useState("");
	const ready = body.trim() !== "";

	async function send() {
		if (!ready) return;
		const text = body;
		setBody("");
		const kept = await talk.comment({ body: text, replyTo });
		if (kept === false) setBody(text);
	}

	function submit(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		send();
	}

	return { body, setBody, ready, send, submit };
}

// The box to open a thread, as the agent's is: lifted barely a step off the page (the soft grey
// at half strength), its hairline edge, the text over its send arrow; a press anywhere in it but
// the arrow writes in it.
function Box({ talk }: { talk: Talk }) {
	const writing = useWriting(talk, null);
	return (
		<form
			onSubmit={writing.submit}
			onMouseDown={focusText}
			className="flex cursor-text flex-col gap-2 rounded-md border border-hairline bg-hairline-soft/50 p-3"
		>
			<TextEditor
				value={writing.body}
				onChange={writing.setBody}
				label="Leave a comment"
				placeholder="Leave a comment…"
				format="markdown"
				onSubmit={writing.send}
			/>
			<div className="flex justify-end">
				<SendButton label="Comment" hint="Comment (⌘↵)" disabled={!writing.ready} busy={false} />
			</div>
		</form>
	);
}

// The box to reply in a thread, at its card's foot after a hairline, Linear's: the member's
// initial, the text, and its send arrow, on one line that grows as it is written.
function ReplyBox({ replyTo, talk, team }: { replyTo: string; talk: Talk; team: Team }) {
	const writing = useWriting(talk, replyTo);
	const me = memberOf(team.members, team.me);
	return (
		<form
			onSubmit={writing.submit}
			onMouseDown={focusText}
			className="flex cursor-text items-end gap-2 border-hairline border-t px-4 py-2"
		>
			<span className="flex h-8 items-center">
				<Slot>
					<MemberAvatar member={me} size="xs" />
				</Slot>
			</span>
			<div className="min-w-0 flex-1 py-1.5">
				<TextEditor
					value={writing.body}
					onChange={writing.setBody}
					label="Leave a reply"
					placeholder="Leave a reply…"
					format="markdown"
					onSubmit={writing.send}
				/>
			</div>
			<span className="flex h-8 items-center">
				<SendButton label="Reply" hint="Reply (⌘↵)" disabled={!writing.ready} busy={false} />
			</span>
		</form>
	);
}

// A press in the box's empty space puts the caret in its text, as if the box were the text;
// pressing the text itself, or the arrow, is left to them. The text is a rich field, a
// `role="textbox"` (editor/field.tsx).
function focusText(event: MouseEvent<HTMLFormElement>) {
	if (!(event.target instanceof Element)) return;
	if (event.target.closest('[role="textbox"], button')) return;
	event.preventDefault();
	const text = event.currentTarget.querySelector('[role="textbox"]');
	if (text instanceof HTMLElement) text.focus();
}

// The activity's shape while the comments load: a line, then a card.
function EntriesSkeleton() {
	return (
		<div className="flex flex-col gap-2">
			<span className="sr-only">Loading the activity</span>
			<div className="flex h-6 items-center gap-2 px-3">
				<Skeleton className="size-4 rounded-full" />
				<Skeleton className="h-3 w-48" />
			</div>
			<CardSkeleton />
		</div>
	);
}

// A thread card's shape: its writer's line, then a line of text.
function CardSkeleton() {
	return (
		<div className="flex flex-col gap-2 rounded-md border border-hairline px-4 py-3">
			<div className="flex items-center gap-2">
				<Skeleton className="size-4 rounded-full" />
				<Skeleton className="h-3 w-24" />
			</div>
			<Skeleton className="h-3.5 w-2/3" />
		</div>
	);
}
