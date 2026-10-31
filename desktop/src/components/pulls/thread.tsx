import {
	ago,
	Button,
	Editable,
	IconButton,
	Markdown,
	type OverflowAction,
	OverflowMenu,
	SendButton,
	TextEditor,
} from "@xsocial/ui";
import { Check, ChevronsDownUp, Highlighter, Pencil, RotateCcw, Trash2 } from "lucide-react";
import { type FormEvent, type MouseEvent, type ReactNode, useState } from "react";

import { type Annotation, type AnnotationReply, api, attempt, type Member } from "@/api";
import { memberOf, nameOf, type Team } from "@/components/issues/people";
import { MemberAvatar } from "@/components/org/avatar";
import { type Annotating, isPending, type Made } from "@/components/pulls/annotating";
import type { Row } from "@/components/pulls/rows";
import { linesSaid } from "@/components/pulls/selection";
import { useNow } from "@/hooks/now";

// An annotation's thread among a file's lines (threads.ts places it after its last line), and the
// box annotating the lines selected, each a row of the file's card in the virtual list (list.tsx),
// its sides the card's, its foot the card's when it comes last. The thread is a card, as an
// issue's (comments/thread.tsx): who highlighted the lines, which, how long ago, its comment (or
// that there is none), its replies, then the box to reply. Any member resolves it (✓), folding it
// to a line, or opens it again; its maker edits its comment, its maker or an admin deletes it
// (its "…"). One made at a commit its side moved past names the lines it sits on now and says it
// comes from an earlier commit, or, its lines found nowhere, that it is outdated. Every action is
// optimistic (annotating.ts).
//
//   ┌──────────────────────────────────────────────────────────┐
//   │ (o) omar · lines 40–42 · 2 hr. ago · Outdated     (✓) (…) │
//   │ Why twice?                                               │
//   │ ──────────────────────────────────────────────────────── │
//   │ (j) jane · 1 hr. ago                                      │
//   │     Fixed in the next commit.                            │
//   │ ──────────────────────────────────────────────────────── │
//   │ (j) Leave a reply…                                   (↑) │
//   └──────────────────────────────────────────────────────────┘
//   ✓ Resolved by jane · lines 7–9 · Why twice?          (a resolved one, folded)

// A row of a file's card holding `children`: its sides, its foot when it is the card's last row.
function CardRow({ last, children }: { last: boolean; children: ReactNode }) {
	return (
		<div
			data-last={last}
			className="border-code-edge border-x bg-raised px-3 py-2 font-sans data-[last=true]:rounded-b-card data-[last=true]:border-b"
		>
			{children}
		</div>
	);
}

// An annotation's thread row.
export function ThreadRow({
	row,
	annotating,
}: {
	row: Extract<Row, { kind: "thread" }>;
	annotating: Annotating;
}) {
	const sits = { outdated: row.outdated, moved: row.moved, lines: row.lines };
	return (
		<CardRow last={row.last}>
			<ThreadCard annotation={row.annotation} sits={sits} annotating={annotating} />
		</CardRow>
	);
}

// Where a thread sits: the lines it is shown on, whether it moved onto them from an earlier
// commit's, or whether it is outdated (its lines found nowhere now).
type Sits = { outdated: boolean; moved: boolean; lines: { startLine: number; endLine: number } };

// The lines a thread sits on, as said: "lines 43–44", "removed line 7".
function sitsSaid(annotation: Annotation, sits: Sits): string {
	return linesSaid({ side: annotation.side, ...sits.lines });
}

// The thread: folded to a line once resolved, until unfolded; else its card.
function ThreadCard({
	annotation,
	sits,
	annotating,
}: {
	annotation: Annotation;
	sits: Sits;
	annotating: Annotating;
}) {
	const resolved = annotation.resolvedBy !== null;
	if (resolved && !annotating.unfolded.has(annotation.id)) {
		return <Folded annotation={annotation} sits={sits} annotating={annotating} />;
	}
	return (
		<article
			aria-label={`Annotation on ${sitsSaid(annotation, sits)}`}
			className="flex max-w-3xl flex-col rounded-md border border-hairline bg-canvas"
		>
			<Opening annotation={annotation} sits={sits} annotating={annotating} />
			<Replies annotation={annotation} annotating={annotating} />
			<ReplyBox annotation={annotation} annotating={annotating} />
		</article>
	);
}

// A resolved thread as one quiet line, a press unfolding it: "✓ Resolved by jane · lines 7–9 ·
// Why twice?".
function Folded({
	annotation,
	sits,
	annotating,
}: {
	annotation: Annotation;
	sits: Sits;
	annotating: Annotating;
}) {
	const by = nameFor(annotating.team, annotation.resolvedBy);
	return (
		<button
			type="button"
			onClick={() => annotating.unfold(annotation.id, true)}
			className="flex w-full max-w-3xl cursor-pointer items-center gap-2 rounded-md px-2 py-1 text-start text-body-sm text-mute hover:bg-hairline-soft"
		>
			<Check aria-hidden="true" className="size-3.5 shrink-0 text-success" />
			<span className="shrink-0">
				Resolved by {by} · {sitsSaid(annotation, sits)}
			</span>
			<Snippet body={annotation.body} />
		</button>
	);
}

// The first line of a comment, after a dot; nothing for none.
function Snippet({ body }: { body: string | null }) {
	if (body === null) return null;
	const first = body.split("\n").find((text) => text.trim() !== "");
	if (first === undefined) return null;
	return <span className="min-w-0 truncate">· {first}</span>;
}

// Who highlighted the lines, which, how long ago, whether from an earlier commit, outdated or
// edited, then resolving and its "…"; under them its comment, or, editing, a field in its place.
function Opening({
	annotation,
	sits,
	annotating,
}: {
	annotation: Annotation;
	sits: Sits;
	annotating: Annotating;
}) {
	const now = useNow(60_000);
	const [editing, setEditing] = useState(false);
	const { team } = annotating;
	const maker = memberOf(team.members, annotation.createdBy);
	const actions = annotationActions({
		annotation,
		annotating,
		mine: annotation.createdBy === team.me,
		onEdit: () => setEditing(true),
	});
	return (
		<div className="group/comment flex flex-col gap-1.5 px-4 py-3">
			<div className="flex min-h-6 items-center gap-2 text-body-sm text-mute">
				<MemberAvatar member={maker} size="xs" />
				<span className="text-label-sm text-ink">{nameOf(emailOf(maker))}</span>
				<span>· {sitsSaid(annotation, sits)}</span>
				<span>· {ago(annotation.createdAt, now)}</span>
				<Flag shown={sits.moved}>· From an earlier commit</Flag>
				<Flag shown={sits.outdated}>· Outdated</Flag>
				<Flag shown={annotation.updatedAt > annotation.createdAt}>(edited)</Flag>
				<span className="ms-auto flex items-center gap-1">
					<Fold annotation={annotation} annotating={annotating} />
					<Resolve annotation={annotation} annotating={annotating} />
					<OverflowMenu label="Annotation actions" actions={actions} />
				</span>
			</div>
			<Comment
				annotation={annotation}
				annotating={annotating}
				editing={editing}
				onDone={() => setEditing(false)}
			/>
		</div>
	);
}

// A word set after the line's facts, when it holds: "Outdated", "(edited)".
function Flag({ shown, children }: { shown: boolean; children: ReactNode }) {
	if (!shown) return null;
	return <span>{children}</span>;
}

// Folds a resolved thread back to its line; nothing for an open one.
function Fold({ annotation, annotating }: { annotation: Annotation; annotating: Annotating }) {
	if (annotation.resolvedBy === null) return null;
	return (
		<IconButton
			label="Fold"
			size="sm"
			icon={<ChevronsDownUp aria-hidden="true" />}
			onClick={() => annotating.unfold(annotation.id, false)}
		/>
	);
}

// Resolves the thread (✓), folding it, or opens a resolved one again; waiting while it is made.
function Resolve({ annotation, annotating }: { annotation: Annotation; annotating: Annotating }) {
	const pending = isPending(annotation.id);
	if (annotation.resolvedBy !== null) {
		return (
			<IconButton
				label="Reopen"
				size="sm"
				icon={<RotateCcw aria-hidden="true" />}
				onClick={() => annotating.resolve(annotation.id, false)}
			/>
		);
	}
	return (
		<IconButton
			label="Resolve"
			size="sm"
			disabled={pending}
			icon={<Check aria-hidden="true" />}
			onClick={() => {
				annotating.unfold(annotation.id, false);
				annotating.resolve(annotation.id, true);
			}}
		/>
	);
}

// What an annotation's "…" offers: its maker edits its comment (adds one to lines only
// highlighted) and deletes it; an admin deletes it; nothing while it is made, or for anyone else.
function annotationActions({
	annotation,
	annotating,
	mine,
	onEdit,
}: {
	annotation: Annotation;
	annotating: Annotating;
	mine: boolean;
	onEdit: () => void;
}): OverflowAction[] {
	if (isPending(annotation.id)) return [];
	const edit: OverflowAction = {
		label: annotation.body === null ? "Add a comment" : "Edit comment",
		icon: <Pencil aria-hidden="true" />,
		onClick: onEdit,
	};
	const remove: OverflowAction = {
		label: "Delete",
		icon: <Trash2 aria-hidden="true" />,
		danger: true,
		onClick: () => annotating.remove(annotation.id),
	};
	if (mine) return [edit, remove];
	if (annotating.admin) return [remove];
	return [];
}

// The annotation's comment as markdown; that it has none, quietly; or, editing, a field over it,
// saved as it is left (an empty one taking the comment away, leaving the lines highlighted).
function Comment({
	annotation,
	annotating,
	editing,
	onDone,
}: {
	annotation: Annotation;
	annotating: Annotating;
	editing: boolean;
	onDone: () => void;
}) {
	if (editing) {
		return (
			<Editable
				value={shownText(annotation.body)}
				label="The comment"
				format="markdown"
				focusOnMount
				save={async (text) => {
					annotating.edit(annotation.id, bodyOf(text));
					return true;
				}}
				onDone={onDone}
			/>
		);
	}
	if (annotation.body === null) {
		return <p className="text-body-sm text-mute">Highlighted, without a comment.</p>;
	}
	return <Markdown text={annotation.body} openLink={(url) => attempt(() => api.openLink(url))} />;
}

// What a box shows of a text: the text; for none (nothing written yet, lines only highlighted),
// an empty box to write it in.
function shownText(text: string | null | undefined): string {
	if (text === null || text === undefined) return "";
	return text;
}

// A comment's text as kept: trimmed, none when nothing is left. " Why? " → "Why?"; "  " → none.
function bodyOf(text: string): string | null {
	const body = text.trim();
	if (body === "") return null;
	return body;
}

// The replies, after a hairline across the card, each one's text set in under its writer's name,
// an inset hairline between them; nothing for none.
function Replies({ annotation, annotating }: { annotation: Annotation; annotating: Annotating }) {
	if (annotation.replies.length === 0) return null;
	return (
		<div className="flex flex-col border-hairline border-t">
			{annotation.replies.map((reply, at) => (
				<ReplyItem key={reply.id} reply={reply} inset={at > 0} annotating={annotating} />
			))}
		</div>
	);
}

// One reply: its writer, how long ago, its "…" (edit and delete for its writer, delete for an
// admin), its text set in; after an inset hairline unless it is the first.
function ReplyItem({
	reply,
	inset,
	annotating,
}: {
	reply: AnnotationReply;
	inset: boolean;
	annotating: Annotating;
}) {
	const now = useNow(60_000);
	const [editing, setEditing] = useState(false);
	const { team } = annotating;
	const writer = memberOf(team.members, reply.createdBy);
	const actions = replyActions({
		reply,
		annotating,
		mine: reply.createdBy === team.me,
		onEdit: () => setEditing(true),
	});
	return (
		<div>
			<Inset shown={inset} />
			<div className="group/comment flex flex-col gap-1.5 px-4 py-3">
				<div className="flex min-h-6 items-center gap-2 text-body-sm text-mute">
					<MemberAvatar member={writer} size="xs" />
					<span className="text-label-sm text-ink">{nameOf(emailOf(writer))}</span>
					<span>{ago(reply.createdAt, now)}</span>
					<Flag shown={reply.updatedAt > reply.createdAt}>(edited)</Flag>
					<span className="ms-auto">
						<OverflowMenu label="Reply actions" actions={actions} />
					</span>
				</div>
				<div className="ps-6">
					<ReplyText
						reply={reply}
						annotating={annotating}
						editing={editing}
						onDone={() => setEditing(false)}
					/>
				</div>
			</div>
		</div>
	);
}

// The hairline between two replies, from where their text starts to the card's edge.
function Inset({ shown }: { shown: boolean }) {
	if (!shown) return null;
	return <div aria-hidden="true" className="ms-10 border-hairline border-t" />;
}

// What a reply's "…" offers; nothing while it is made, or for anyone but its writer or an admin.
function replyActions({
	reply,
	annotating,
	mine,
	onEdit,
}: {
	reply: AnnotationReply;
	annotating: Annotating;
	mine: boolean;
	onEdit: () => void;
}): OverflowAction[] {
	if (isPending(reply.id)) return [];
	const edit: OverflowAction = {
		label: "Edit",
		icon: <Pencil aria-hidden="true" />,
		onClick: onEdit,
	};
	const remove: OverflowAction = {
		label: "Delete",
		icon: <Trash2 aria-hidden="true" />,
		danger: true,
		onClick: () => annotating.removeReply(reply.id),
	};
	if (mine) return [edit, remove];
	if (annotating.admin) return [remove];
	return [];
}

// A reply's text as markdown, or, editing, a field over it saved as it is left (an empty one
// leaving it as it was: a reply always says something).
function ReplyText({
	reply,
	annotating,
	editing,
	onDone,
}: {
	reply: AnnotationReply;
	annotating: Annotating;
	editing: boolean;
	onDone: () => void;
}) {
	if (editing) {
		return (
			<Editable
				value={reply.body}
				label="The reply"
				format="markdown"
				focusOnMount
				save={async (text) => {
					const body = bodyOf(text);
					if (body !== null) annotating.editReply(reply.id, body);
					return true;
				}}
				onDone={onDone}
			/>
		);
	}
	return <Markdown text={reply.body} openLink={(url) => attempt(() => api.openLink(url))} />;
}

// What is written in a box, kept by `key` in `writing` as it is typed, so the box scrolled out of
// the list and back keeps it; taken away once sent.
function useWritten(writing: Map<string, string>, key: string) {
	const [text, setText] = useState(() => shownText(writing.get(key)));
	return {
		text,
		write: (next: string) => {
			setText(next);
			writing.set(key, next);
		},
		clear: () => {
			setText("");
			writing.delete(key);
		},
	};
}

// The box to reply in the thread, at its card's foot after a hairline: the member's initial, the
// text, its send arrow; ⌘↵ sends it too. None while the annotation is made (no id to reply to).
function ReplyBox({ annotation, annotating }: { annotation: Annotation; annotating: Annotating }) {
	const written = useWritten(annotating.writing, `reply:${annotation.id}`);
	const me = memberOf(annotating.team.members, annotating.team.me);
	if (isPending(annotation.id)) return null;
	const ready = written.text.trim() !== "";

	function send() {
		const body = bodyOf(written.text);
		if (body === null) return;
		annotating.reply(annotation.id, body);
		written.clear();
	}

	return (
		<form
			onSubmit={(event: FormEvent<HTMLFormElement>) => {
				event.preventDefault();
				send();
			}}
			onMouseDown={focusText}
			className="flex cursor-text items-end gap-2 border-hairline border-t px-4 py-2"
		>
			<span className="flex h-8 items-center">
				<MemberAvatar member={me} size="xs" />
			</span>
			<div className="min-w-0 flex-1 py-1.5">
				<TextEditor
					value={written.text}
					onChange={written.write}
					label="Leave a reply"
					placeholder="Leave a reply…"
					format="markdown"
					onSubmit={send}
				/>
			</div>
			<span className="flex h-8 items-center">
				<SendButton label="Reply" hint="Reply (⌘↵)" disabled={!ready} busy={false} />
			</span>
		</form>
	);
}

// The lines selected, as the box annotating them makes them, without their comment.
export type Draft = Omit<Made, "body">;

// The box annotating the lines selected, after the last of them: which lines, the comment, and
// three ways out: Cancel (Esc), Highlight (the lines alone, no comment), Comment (⌘↵, the arrow).
//
//   Lines 40–42
//   ┌──────────────────────────────────────────────────────────┐
//   │ Leave a comment, or highlight the lines alone…           │
//   └──────────────────────────────────────────────────────────┘
//                                 (Cancel) (🖍 Highlight)  (↑)
export function DraftRow({
	row,
	draft,
	annotating,
	onDone,
}: {
	row: Extract<Row, { kind: "draft" }>;
	draft: Draft | null;
	annotating: Annotating;
	onDone: () => void;
}) {
	if (draft === null) return null;
	return (
		<CardRow last={row.last}>
			<DraftBox draft={draft} annotating={annotating} onDone={onDone} />
		</CardRow>
	);
}

function DraftBox({
	draft,
	annotating,
	onDone,
}: {
	draft: Draft;
	annotating: Annotating;
	onDone: () => void;
}) {
	const written = useWritten(annotating.writing, "draft");
	const ready = written.text.trim() !== "";

	// Annotates the lines with the comment written, or none (Highlight), then closes the box.
	function annotate(body: string | null) {
		annotating.annotate({ ...draft, body });
		written.clear();
		onDone();
	}

	function cancel() {
		written.clear();
		onDone();
	}

	return (
		<form
			aria-label={`Annotate ${linesSaid(draft)}`}
			onSubmit={(event: FormEvent<HTMLFormElement>) => {
				event.preventDefault();
				if (ready) annotate(bodyOf(written.text));
			}}
			onMouseDown={focusText}
			className="flex max-w-3xl cursor-text flex-col gap-2 rounded-md border border-hairline bg-canvas p-3"
		>
			<span className="text-label-sm text-ink first-letter:uppercase">{linesSaid(draft)}</span>
			<div>
				<TextEditor
					value={written.text}
					onChange={written.write}
					label="Leave a comment"
					placeholder="Leave a comment, or highlight the lines alone…"
					format="markdown"
					focusOnMount
					onSubmit={() => {
						if (ready) annotate(bodyOf(written.text));
					}}
					onCancel={cancel}
				/>
			</div>
			<div className="flex items-center justify-end gap-2">
				<Button variant="ghost" onClick={cancel}>
					Cancel
				</Button>
				<Button
					variant="ghost"
					icon={<Highlighter aria-hidden="true" className="size-4" />}
					onClick={() => annotate(null)}
				>
					Highlight
				</Button>
				<SendButton label="Comment" hint="Comment (⌘↵)" disabled={!ready} busy={false} />
			</div>
		</form>
	);
}

// A press in a box's empty space puts the caret in its text, as if the box were the text;
// pressing the text itself, or a button, is left to them.
function focusText(event: MouseEvent<HTMLElement>) {
	if (!(event.target instanceof Element)) return;
	if (event.target.closest('[role="textbox"], button')) return;
	event.preventDefault();
	const text = event.currentTarget.querySelector('[role="textbox"]');
	if (text instanceof HTMLElement) text.focus();
}

// A member's name by their id: "jane"; "a former member" once they left; "someone" for none.
function nameFor(team: Team, id: string | null): string {
	if (id === null) return "someone";
	const member = memberOf(team.members, id);
	if (member === null) return "a former member";
	return nameOf(member.email);
}

// The writer's email, as their name is made from it; "someone" for one who left the org.
function emailOf(writer: Member | null): string {
	if (writer === null) return "someone";
	return writer.email;
}
