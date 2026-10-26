import { Editable, IconButton, MarkdownEditor, More, SidePeek, Skeleton } from "@xsocial/ui";
import { ChevronRight, Lightbulb, Plus, Trash2 } from "lucide-react";

import { api, attempt, type Issue, type IssueBrief, type IssueChange } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { library } from "@/components/content/library";
import { madeName } from "@/components/issues/days";
import { stepsOf } from "@/components/issues/grouping";
import { StatusIcon } from "@/components/issues/icons";
import { memberOf, nameOf, type Team } from "@/components/issues/people";
import {
	AssigneePicker,
	DuePicker,
	IdeasPicker,
	LabelsPicker,
	ParentPicker,
	PriorityPicker,
	ProjectPicker,
	StatusPicker,
} from "@/components/issues/pickers";
import { IssueRow, Steps } from "@/components/issues/row";
import { Thread } from "@/components/issues/thread";
import { useAutosave } from "@/hooks/autosave";
import { type Loaded, useCommand } from "@/hooks/command";
import { useFrame } from "@/hooks/frame";
import { type Pages, usePages } from "@/hooks/pages";
import { request } from "@/showing";

// An issue opened in its side peek, Linear's issue view: its title, edited where it shows; its
// properties as a row of chips, each changed from its menu; its description, a rich editor saved a
// moment after each pause; its sub-issues, each a row as in the lists, with how far they are and
// "+" to add one; and who opened it, when. Its bar holds the path to it (its parent, which opens
// when pressed, then its number) and remove.
//
//   ┌──────────────────────────────────────────────────────┐
//   │ #12 Launch the hiring series › #42           🗑  [×] │
//   │                                                      │
//   │ Draft the hiring post                                │
//   │ (◔ In Progress) (▮▮▯ High) (j jane) (🏷) (🗓 Nov 2) (⑂ #12) │
//   │                                                      │
//   │ - why we hire slowly                                 │
//   │                                                      │
//   │ Sub-issues  ◔ 1/2                                 +  │
//   │ ---  #43  ●  Write the caption             Oct 26    │
//   │ ---  #44  ○  Pick a picture                Oct 26    │
//   │                                                      │
//   │ Opened by jane · Oct 26                              │
//   │                                                      │
//   │ Activity: the comments, and a box to write one       │
//   └──────────────────────────────────────────────────────┘
//
// Keyed by the issue, so opening another starts afresh (and saves what was being written).
export function IssuePeek({
	id,
	team,
	today,
	onOpen,
	onNewStep,
	onClose,
}: {
	id: string;
	team: Team;
	today: Date;
	// Opens another issue in its place: its parent, one of its sub-issues.
	onOpen: (id: string) => void;
	// Makes a sub-issue of the issue `parentId`, in its project `projectId`.
	onNewStep: (parentId: string, projectId: string | null) => void;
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
			actions={<Bar issue={issue} onOpen={onOpen} onClose={onClose} />}
		>
			<Body issue={issue} team={team} today={today} onOpen={onOpen} onNewStep={onNewStep} />
		</SidePeek>
	);
}

// The peek's name for screen readers: the issue's number and title, once loaded.
function titleOf(issue: Loaded<Issue>): string {
	if (issue.state !== "ready") return "Issue";
	return `#${issue.data.number} ${issue.data.title}`;
}

function Bar({
	issue,
	onOpen,
	onClose,
}: {
	issue: Loaded<Issue>;
	onOpen: (id: string) => void;
	onClose: () => void;
}) {
	if (issue.state !== "ready") return null;
	const shown = issue.data;
	return (
		<>
			<ParentStep parent={shown.parent} onOpen={onOpen} />
			<span className="shrink-0 text-label-sm text-mute tabular-nums">#{shown.number}</span>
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

// The path's step before the issue's number: its parent, which opens in its place when pressed,
// then a chevron. "#12 Launch the hiring series ›"; nothing for a top-level issue.
function ParentStep({
	parent,
	onOpen,
}: {
	parent: IssueBrief | null;
	onOpen: (id: string) => void;
}) {
	if (parent === null) return null;
	return (
		<>
			<button
				type="button"
				onClick={() => onOpen(parent.id)}
				className="flex min-w-0 cursor-pointer items-center gap-1.5 text-label-sm text-mute hover:text-ink"
			>
				<StatusIcon status={parent.status} />
				<span className="shrink-0 tabular-nums">#{parent.number}</span>
				<span dir="auto" className="truncate">
					{parent.title}
				</span>
			</button>
			<ChevronRight aria-hidden="true" className="size-3.5 shrink-0 text-faint" />
		</>
	);
}

type Opening = {
	onOpen: (id: string) => void;
	onNewStep: (parentId: string, projectId: string | null) => void;
};

function Body({
	issue,
	team,
	today,
	onOpen,
	onNewStep,
}: { issue: Loaded<Issue>; team: Team; today: Date } & Opening) {
	if (issue.state === "loading") return <Loading />;
	if (issue.state === "failed") return <Unavailable what="this issue" />;
	return (
		<Sheet issue={issue.data} team={team} today={today} onOpen={onOpen} onNewStep={onNewStep} />
	);
}

function Sheet({
	issue,
	team,
	today,
	onOpen,
	onNewStep,
}: { issue: Issue; team: Team; today: Date } & Opening) {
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
				<ProjectPicker
					projectId={projectIdOf(issue)}
					known={issue.project}
					onChange={(projectId) => save({ projectId })}
				/>
				<ParentPicker issue={issue} onChange={(parentId) => save({ parentId })} />
				<IdeasPicker has={issue.ideas} onChange={(ideaIds) => save({ ideaIds })} />
			</div>
			<Ideas ideas={issue.ideas} />
			<Description issue={issue} />
			<SubIssues
				issue={issue}
				team={team}
				today={today}
				onOpen={onOpen}
				onNew={() => onNewStep(issue.id, projectIdOf(issue))}
			/>
			<Opened issue={issue} team={team} today={today} />
			<Thread issue={issue.id} team={team} />
		</div>
	);
}

// The ideas it carries out, each a link opening it on Content's Ideas board, its peek open;
// nothing for none.
//
//   💡 Why we hire slowly   💡 Our first 100 customers
function Ideas({ ideas }: { ideas: Issue["ideas"] }) {
	if (ideas.length === 0) return null;
	return (
		<ul aria-label="Ideas it carries out" className="flex flex-wrap gap-x-3 gap-y-1">
			{ideas.map((idea) => (
				<li key={idea.id}>
					<button
						type="button"
						onClick={() => request({ kind: "idea", id: idea.id, page: "ideas" })}
						className="flex max-w-72 cursor-pointer items-center gap-1.5 text-body-sm text-body hover:text-ink"
					>
						<Lightbulb aria-hidden="true" className="size-3.5 shrink-0" />
						<span dir="auto" className="truncate">
							{idea.title}
						</span>
					</button>
				</li>
			))}
		</ul>
	);
}

// The project an issue belongs to, by its id; none for none. A sub-issue made from it starts in
// the same one.
function projectIdOf(issue: Issue): string | null {
	if (issue.project === null) return null;
	return issue.project.id;
}

// Its sub-issues, Linear's: a header with how far they are and "+", then each as a list's row,
// changed where it is and opening in this one's place; the header and "+" alone while it has none.
function SubIssues({
	issue,
	team,
	today,
	onOpen,
	onNew,
}: {
	issue: Issue;
	team: Team;
	today: Date;
	onOpen: (id: string) => void;
	onNew: () => void;
}) {
	const [steps, more] = usePages(
		(from) => api.issues(stepsOf(issue.id), from),
		`steps:${issue.id}`,
		(step) => step.id,
	);
	return (
		<section aria-label="Sub-issues" className="flex flex-col border-hairline border-t pt-3">
			<header className="flex h-8 items-center gap-2">
				<h3 className="text-label-sm text-ink">Sub-issues</h3>
				<Steps done={issue.subIssues.done} total={issue.subIssues.total} />
				<span className="ms-auto">
					<IconButton
						label="Add a sub-issue"
						size="sm"
						icon={<Plus aria-hidden="true" className="size-4" />}
						onClick={onNew}
					/>
				</span>
			</header>
			<StepRows steps={steps} team={team} today={today} onOpen={onOpen} onMore={more} />
		</section>
	);
}

function StepRows({
	steps,
	team,
	today,
	onOpen,
	onMore,
}: {
	steps: Loaded<Pages<Issue>>;
	team: Team;
	today: Date;
	onOpen: (id: string) => void;
	onMore: (from: string) => void;
}) {
	if (steps.state === "loading") return <Skeleton className="my-2 h-4 w-2/3" label="Loading" />;
	if (steps.state === "failed") return <Unavailable what="the sub-issues" />;
	return (
		<ul className="-mx-3">
			{steps.data.items.map((step) => (
				<IssueRow key={step.id} issue={step} team={team} today={today} onOpen={onOpen} />
			))}
			<More next={steps.data.next} onMore={onMore}>
				<Skeleton className="mx-3 my-2 h-4 w-1/2" />
			</More>
		</ul>
	);
}

// The description, saved a moment after each pause; emptied, it is taken off.
function Description({ issue }: { issue: Issue }) {
	const save = useAutosave(async (description: string) => {
		const written = description.trim() === "" ? null : description;
		await api.updateIssue({ key: issue.id, change: { description: written } });
	}, issue.id);
	return (
		<div className="flex min-h-24 flex-col border-hairline border-t pt-4">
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
