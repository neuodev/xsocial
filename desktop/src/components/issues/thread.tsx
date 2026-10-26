import { ago, Editable, GrowingText, IconButton, Markdown, More, Skeleton } from "@xsocial/ui";
import { ArrowUp, Pencil, Trash2 } from "lucide-react";
import { useState } from "react";

import { api, attempt, type IssueComment, type Member } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { memberOf, nameOf, type Team } from "@/components/issues/people";
import { Initial } from "@/components/issues/pickers";
import type { Loaded } from "@/hooks/command";
import { type Pages, usePages } from "@/hooks/pages";

// An issue's comments at the foot of its peek, Linear's activity: oldest first, each with its
// writer's initial and name, how long ago (and "edited" once it was), its text as markdown; its
// writer edits it in place and removes it, an admin removes anyone's, from the buttons on hover.
// Under them, the box to write one, sent with ⌘↵ or its arrow.
//
//   Activity
//   (j) jane · 2 hr. ago                                 ✎ 🗑
//       Start with why, then how.
//   (o) omar · now · edited
//       Agreed, and a picture?
//   ┌──────────────────────────────────────────────────────┐
//   │ Leave a comment…                                 (↑) │
//   └──────────────────────────────────────────────────────┘
export function Thread({ issue, team }: { issue: string; team: Team }) {
	const [comments, more] = usePages(
		(from) => api.issueComments(issue, from),
		`comments:${issue}`,
		(comment) => comment.id,
	);
	return (
		<section aria-label="Activity" className="flex flex-col gap-3 border-hairline border-t pt-3">
			<h3 className="text-label-sm text-ink">Activity</h3>
			<Comments comments={comments} team={team} onMore={more} />
			<Box issue={issue} />
		</section>
	);
}

function Comments({
	comments,
	team,
	onMore,
}: {
	comments: Loaded<Pages<IssueComment>>;
	team: Team;
	onMore: (from: string) => void;
}) {
	if (comments.state === "loading") return <CommentSkeleton />;
	if (comments.state === "failed") return <Unavailable what="the comments" />;
	const now = Date.now();
	return (
		<ol className="flex flex-col gap-4">
			{comments.data.items.map((comment) => (
				<Comment key={comment.id} comment={comment} team={team} now={now} />
			))}
			<More next={comments.data.next} onMore={onMore}>
				<CommentSkeleton />
			</More>
		</ol>
	);
}

// One comment: its writer and when, then its text; editing, a field in its place.
function Comment({ comment, team, now }: { comment: IssueComment; team: Team; now: number }) {
	const [editing, setEditing] = useState(false);
	const writer = memberOf(team.members, comment.createdBy);
	const mine = comment.createdBy === team.me;
	return (
		<li className="group/comment flex gap-2.5">
			<Writer writer={writer} />
			<div className="flex min-w-0 flex-1 flex-col gap-1">
				<div className="flex h-6 items-center gap-1.5 text-body-sm">
					<span className="text-label-sm text-ink">{nameOf(emailOf(writer))}</span>
					<span className="text-mute">· {ago(comment.createdAt, now)}</span>
					<Edited comment={comment} />
					<Actions
						comment={comment}
						mine={mine}
						admin={isAdmin(team, team.me)}
						onEdit={() => setEditing(true)}
					/>
				</div>
				<Text comment={comment} editing={editing} onDone={() => setEditing(false)} />
			</div>
		</li>
	);
}

// The writer's initial, or a blank disc for one who left the org.
function Writer({ writer }: { writer: Member | null }) {
	return (
		<span className="pt-1">
			<Initial email={emailOf(writer)} />
		</span>
	);
}

// The writer's email, as their name is made from it; "someone" for one who left the org.
function emailOf(writer: Member | null): string {
	if (writer === null) return "someone";
	return writer.email;
}

// Whether the member `id` is one of the org's admins.
function isAdmin(team: Team, id: string | null): boolean {
	const member = memberOf(team.members, id);
	if (member === null) return false;
	return member.role === "admin";
}

// "· edited", once it was.
function Edited({ comment }: { comment: IssueComment }) {
	if (comment.updatedAt <= comment.createdAt) return null;
	return <span className="text-mute">· edited</span>;
}

// Edit (its writer) and remove (its writer, an admin), at the line's end, shown on hover.
function Actions({
	comment,
	mine,
	admin,
	onEdit,
}: {
	comment: IssueComment;
	mine: boolean;
	admin: boolean;
	onEdit: () => void;
}) {
	return (
		<span className="ms-auto flex opacity-0 transition-opacity group-focus-within/comment:opacity-100 group-hover/comment:opacity-100">
			<EditButton show={mine} onEdit={onEdit} />
			<RemoveButton show={mine || admin} id={comment.id} />
		</span>
	);
}

function EditButton({ show, onEdit }: { show: boolean; onEdit: () => void }) {
	if (!show) return null;
	return (
		<IconButton
			label="Edit the comment"
			size="sm"
			icon={<Pencil aria-hidden="true" className="size-3.5" />}
			onClick={onEdit}
		/>
	);
}

function RemoveButton({ show, id }: { show: boolean; id: string }) {
	if (!show) return null;
	return (
		<IconButton
			label="Delete the comment"
			size="sm"
			icon={<Trash2 aria-hidden="true" className="size-3.5" />}
			onClick={() => attempt(() => api.removeIssueComment(id))}
		/>
	);
}

// The comment's text as markdown, or, editing, a field over it saved as it is left (⌘↵ too).
function Text({
	comment,
	editing,
	onDone,
}: {
	comment: IssueComment;
	editing: boolean;
	onDone: () => void;
}) {
	if (editing) {
		return (
			<Editable
				value={comment.body}
				label="The comment"
				focusOnMount
				save={(body) => attempt(() => api.editIssueComment({ id: comment.id, body }))}
				onDone={onDone}
			/>
		);
	}
	return <Markdown text={comment.body} openLink={(url) => attempt(() => api.openLink(url))} />;
}

// The box to write a comment: a growing field and its send arrow, which ⌘↵ presses too; cleared
// once it is sent.
function Box({ issue }: { issue: string }) {
	const [body, setBody] = useState("");
	const [busy, setBusy] = useState(false);
	const ready = body.trim() !== "";

	async function send() {
		if (!ready || busy) return;
		setBusy(true);
		const sent = await attempt(() => api.commentOnIssue({ key: issue, body }));
		setBusy(false);
		if (sent) setBody("");
	}

	return (
		<div className="flex items-end gap-2 rounded-md border border-hairline bg-canvas-elevated px-3 py-2 focus-within:border-mute">
			<div className="min-w-0 flex-1 py-1">
				<GrowingText
					value={body}
					onChange={setBody}
					label="Leave a comment"
					placeholder="Leave a comment…"
					onSubmit={send}
				/>
			</div>
			<IconButton
				label="Send the comment"
				hint="⌘↵"
				tone="outline"
				icon={<ArrowUp aria-hidden="true" />}
				disabled={!ready || busy}
				onClick={send}
			/>
		</div>
	);
}

// A comment's shape while the thread loads: a disc and two lines.
function CommentSkeleton() {
	return (
		<div className="flex gap-2.5">
			<span className="sr-only">Loading the comments</span>
			<Skeleton className="size-4 rounded-full" />
			<div className="flex flex-1 flex-col gap-1.5">
				<Skeleton className="h-3.5 w-24" />
				<Skeleton className="h-3.5 w-2/3" />
			</div>
		</div>
	);
}
