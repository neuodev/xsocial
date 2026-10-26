import { Editable, IconButton, MarkdownEditor, SidePeek, Skeleton } from "@xsocial/ui";
import { Trash2 } from "lucide-react";

import { api, attempt, type Issue, type IssueChange } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { library } from "@/components/content/library";
import { madeName } from "@/components/issues/days";
import { memberOf, nameOf, type Team } from "@/components/issues/people";
import {
	AssigneePicker,
	DuePicker,
	LabelsPicker,
	PriorityPicker,
	StatusPicker,
} from "@/components/issues/pickers";
import { useAutosave } from "@/hooks/autosave";
import { type Loaded, useCommand } from "@/hooks/command";
import { useFrame } from "@/hooks/frame";

// An issue opened in its side peek, Linear's issue view: its title, edited where it shows; its
// properties as a row of chips, each changed from its menu; its description, a rich editor saved a
// moment after each pause; and who opened it, when. Its bar holds its number and remove.
//
//   ┌──────────────────────────────────────────────────────┐
//   │ #42                                          🗑  [×] │
//   │                                                      │
//   │ Draft the hiring post                                │
//   │ (◔ In Progress) (▮▮▯ High) (j jane) (🏷 Labels) (🗓 Nov 2) │
//   │                                                      │
//   │ - why we hire slowly                                 │
//   │ - one bad hire costs a year                          │
//   │                                                      │
//   │ Opened by jane · Oct 26                              │
//   └──────────────────────────────────────────────────────┘
//
// Keyed by the issue, so opening another starts afresh (and saves what was being written).
export function IssuePeek({
	id,
	team,
	today,
	onClose,
}: {
	id: string;
	team: Team;
	today: Date;
	onClose: () => void;
}) {
	const [issue] = useCommand(() => api.issue(id), id);
	const { panel } = useFrame();
	return (
		<SidePeek
			open
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
			title={titleOf(issue)}
			container={panel}
			actions={<Bar issue={issue} onClose={onClose} />}
		>
			<Body issue={issue} team={team} today={today} />
		</SidePeek>
	);
}

// The peek's name for screen readers: the issue's number and title, once loaded.
function titleOf(issue: Loaded<Issue>): string {
	if (issue.state !== "ready") return "Issue";
	return `#${issue.data.number} ${issue.data.title}`;
}

function Bar({ issue, onClose }: { issue: Loaded<Issue>; onClose: () => void }) {
	if (issue.state !== "ready") return null;
	const shown = issue.data;
	return (
		<>
			<span className="text-label-sm text-mute tabular-nums">#{shown.number}</span>
			<span className="ms-auto" />
			<IconButton
				label="Delete this issue"
				hint="Its number is never given again. To give up on it, cancel it instead."
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={async () => {
					if (await attempt(() => api.removeIssue(shown.id))) onClose();
				}}
			/>
		</>
	);
}

function Body({ issue, team, today }: { issue: Loaded<Issue>; team: Team; today: Date }) {
	if (issue.state === "loading") return <Loading />;
	if (issue.state === "failed") return <Unavailable what="this issue" />;
	return <Sheet issue={issue.data} team={team} today={today} />;
}

function Sheet({ issue, team, today }: { issue: Issue; team: Team; today: Date }) {
	const save = (change: IssueChange) => attempt(() => api.updateIssue({ key: issue.id, change }));
	return (
		<div className="flex flex-1 flex-col gap-4">
			<Editable
				value={issue.title}
				label="The issue's title"
				singleLine
				save={(title) => save({ title })}
				className="text-heading-md text-ink"
			/>
			<div className="flex flex-wrap items-center gap-1.5">
				<StatusPicker look="chip" status={issue.status} onChange={(status) => save({ status })} />
				<PriorityPicker
					look="chip"
					priority={issue.priority}
					onChange={(priority) => save({ priority })}
				/>
				<AssigneePicker
					look="chip"
					assigneeId={issue.assigneeId}
					members={team.members}
					me={team.me}
					onChange={(assigneeId) => save({ assigneeId })}
				/>
				<LabelsPicker
					has={issue.labels}
					labels={team.labels}
					onChange={(labelIds) => save({ labelIds })}
				/>
				<DuePicker dueOn={issue.dueOn} today={today} onChange={(dueOn) => save({ dueOn })} />
			</div>
			<Description issue={issue} />
			<Opened issue={issue} team={team} today={today} />
		</div>
	);
}

// The description, saved a moment after each pause; emptied, it is taken off.
function Description({ issue }: { issue: Issue }) {
	const save = useAutosave(async (description: string) => {
		const written = description.trim() === "" ? null : description;
		await api.updateIssue({ key: issue.id, change: { description: written } });
	}, issue.id);
	return (
		<div className="flex flex-1 flex-col border-hairline border-t pt-4">
			<MarkdownEditor
				value={shownOf(issue.description)}
				onChange={save}
				label="The issue's description"
				placeholder="Add a description, or type / for headings, lists, images…"
				library={library}
			/>
		</div>
	);
}

// What the editor opens on: the description, or an empty page for an issue with none.
function shownOf(description: string | null): string {
	if (description === null) return "";
	return description;
}

// Who opened it and when, at the foot: "Opened by jane · Oct 26"; "someone" for one who left.
function Opened({ issue, team, today }: { issue: Issue; team: Team; today: Date }) {
	const opener = memberOf(team.members, issue.createdBy);
	const who = opener === null ? "someone" : nameOf(opener.email);
	return (
		<p className="text-body-sm text-mute">
			Opened by {who} · {madeName(issue.createdAt, today)}
		</p>
	);
}

// An issue's shape while it loads: a title, its chips, a few lines.
function Loading() {
	return (
		<div className="flex flex-col gap-4">
			<span className="sr-only">Loading the issue</span>
			<Skeleton className="h-7 w-2/3" />
			<div className="flex gap-1.5">
				<Skeleton className="h-7 w-24 rounded-full" />
				<Skeleton className="h-7 w-20 rounded-full" />
				<Skeleton className="h-7 w-20 rounded-full" />
			</div>
			<Skeleton className="h-4 w-full" />
			<Skeleton className="h-4 w-5/6" />
		</div>
	);
}
