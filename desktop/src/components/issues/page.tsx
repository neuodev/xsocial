import type { IssueId, LiveItem, ProjectId } from "@xsocial/common";
import { IconButton, MarkdownEditor, More, quoteSource, Skeleton } from "@xsocial/ui";
import { Lightbulb, Plus, Trash2 } from "lucide-react";
import { startTransition, useOptimistic, useState } from "react";

import {
	api,
	type Issue,
	type IssueBrief,
	type IssueChange,
	IssueSchema,
	toastFailure,
} from "@/api";
import type { Topic } from "@/changes";
import { issueTalk, Thread } from "@/components/comments/thread";
import { eventsOf } from "@/components/comments/timeline";
import { LiveLine } from "@/components/common/line";
import { Unavailable } from "@/components/common/unavailable";
import { Viewers } from "@/components/common/viewers";
import { library } from "@/components/content/library";
import { BarActions } from "@/components/frame";
import { changedIssue } from "@/components/issues/changed";
import { stepsOf } from "@/components/issues/grouping";
import { StatusIcon } from "@/components/issues/icons";
import { useKey } from "@/components/issues/keys";
import type { Line } from "@/components/issues/linked";
import type { Team } from "@/components/issues/people";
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
import { IssuePulls } from "@/components/issues/pulls";
import { IssueRow, Steps } from "@/components/issues/row";
import { Card, Field, Sidebar, SidebarSkeleton } from "@/components/issues/sidebar";
import { PullPage } from "@/components/pulls/page";
import { useAutosave } from "@/hooks/autosave";
import { type Loaded, useCommand } from "@/hooks/command";
import { useDetail } from "@/hooks/frame";
import { type Pages, usePages } from "@/hooks/pages";
import { useFresh } from "@/live/fresh";
import { useLive } from "@/live/item";
import { fillText, type LiveText, PAGE, TITLE, useLiveText } from "@/live/text";
import { request } from "@/showing";

/**
 * What an issue, and each of its sub-issues, holds: itself ("issues", also said as an idea it
 * carries out changes, which renames the ideas it names), its labels' names ("issue-labels": a
 * label renamed) and its project's name and status ("projects": the project edited).
 */
const ISSUE_TOPICS: readonly Topic[] = ["issues", "issue-labels", "projects"];

// An issue's own page, Linear's, in the list's place: on the left, what it is (the issue it is a
// step of, its title and description, edited where they show), its sub-issues as rows of the
// lists, and its activity (comments/thread.tsx); on the right, its sidebar's cards (sidebar.tsx): its
// properties, each named beside its value, which opens its menu, and the ideas it carries out.
// Its number and title end the panel's path, the steps before it, or Esc, going back to the list
// it was opened from; delete at the bar's right.
//
//   Work › My issues › #42 Draft the hiring post                                    🗑
//   ┌──────────────────────────────────────────┬───────────────────────────────┐
//   │ Sub-issue of ◔ #12 Launch the series     │ ┌ Properties ─────────────────┐ │
//   │ Draft the hiring post                    │ │ Status    ◔ In Progress     │ │
//   │ - why we hire slowly                     │ │ Priority  ▮▮▯ High          │ │
//   │                                          │ │ Assignee  (j) jane          │ │
//   │ Sub-issues  ◔ 1/2                     +  │ │ Labels    🏷 Content         │ │
//   │ ---  #43  ●  Write the caption  Oct 26   │ │ Due date  🗓 Nov 2           │ │
//   │                                          │ │ Project   ▢ Hiring series   │ │
//   │ Activity                                 │ │ Parent    ⑂ #12             │ │
//   │ (j) jane created the issue · 2 days ago  │ └─────────────────────────────┘ │
//   │ ┌ Leave a comment… ──────────── (↑) ┐    │ ┌ Ideas ──────────────────────┐ │
//   └──────────────────────────────────────────┴───────────────────────────────┘
//
// A pull request opened from its PRs field takes the page's place (components/pulls/page.tsx),
// its full name a step more on the path, Esc back to the issue.
//
// Keyed by the issue, so opening another starts afresh (and saves what was being written).
export function IssuePage({
	id,
	team,
	today,
	onOpen,
	onNewStep,
	onBack,
}: {
	id: string;
	team: Team;
	today: Date;
	// Opens another issue in its place: its parent, one of its sub-issues.
	onOpen: (id: string) => void;
	// Makes a sub-issue of the issue `parentId`, in its project `projectId`.
	onNewStep: (parentId: IssueId, projectId: ProjectId | null) => void;
	// Back to the list it was opened from.
	onBack: () => void;
}) {
	const [issue] = useCommand(() => api.issue(id), id, { topics: ISSUE_TOPICS });
	// The pull request opened from its PRs field, on its own page in the issue's place.
	const [pull, setPull] = useState<Line | null>(null);
	useDetail(nameOf(issue), onBack);
	useKey("Escape", () => back(pull, setPull, onBack));
	if (pull !== null) {
		return <PullPage issueId={id} line={pull} team={team} onBack={() => setPull(null)} />;
	}
	return (
		<>
			<Body
				issue={issue}
				team={team}
				today={today}
				onOpen={onOpen}
				onNewStep={onNewStep}
				onOpenPull={setPull}
			/>
			<BarActions>
				<Viewers item={liveOf(issue)} size="sm" />
				<Remove id={id} onRemoved={onBack} />
			</BarActions>
		</>
	);
}

// Esc: from a pull request's page back to its issue, else from the issue back to the list.
function back(pull: Line | null, close: (pull: null) => void, onBack: () => void) {
	if (pull === null) return onBack();
	close(null);
}

// The issue as its room names it, for who else has it open; none until it loads (it may be
// opened by its number, its id known only then).
function liveOf(issue: Loaded<Issue>): LiveItem | null {
	if (issue.state !== "ready") return null;
	return { kind: "issue", id: issue.data.id };
}

// The path's last step, Linear's: the issue's number and title, "#42 Draft the hiring post",
// once loaded; the bar cuts a long one short with an ellipsis.
function nameOf(issue: Loaded<Issue>): string | null {
	if (issue.state !== "ready") return null;
	return `#${issue.data.number} ${issue.data.title}`;
}

/**
 * Deletes the issue, its sub-issues staying as top-level ones, optimistically: back to the list
 * at once, which loads again without it; a refusal toasts, and the list shows it still there.
 */
function Remove({ id, onRemoved }: { id: string; onRemoved: () => void }) {
	/** Goes back to the list at once, then deletes the issue. */
	function remove() {
		onRemoved();
		toastFailure(api.removeIssue(id));
	}
	return (
		<IconButton
			label="Delete this issue"
			hint="Its number is never given again. To give up on it, cancel it instead."
			icon={<Trash2 aria-hidden="true" className="size-4" />}
			onClick={remove}
		/>
	);
}

type Opening = {
	onOpen: (id: string) => void;
	onNewStep: (parentId: IssueId, projectId: ProjectId | null) => void;
	// Opens one of its pull requests on its own page.
	onOpenPull: (pull: Line) => void;
};

function Body({
	issue,
	team,
	today,
	onOpen,
	onNewStep,
	onOpenPull,
}: { issue: Loaded<Issue>; team: Team; today: Date } & Opening) {
	if (issue.state === "loading") return <Loading />;
	if (issue.state === "failed") return <Unavailable what="this issue" />;
	return (
		<Sheet
			issue={issue.data}
			team={team}
			today={today}
			onOpen={onOpen}
			onNewStep={onNewStep}
			onOpenPull={onOpenPull}
		/>
	);
}

/**
 * The page's two columns: the issue, in a reading column, and its sidebar beside it, each
 * scrolling on its own. Written live by everyone with it open (live/): its title and its
 * description shared as they are typed, and each save's answer shared, so a property set in one
 * window shows in all as it is saved (live/fresh.ts).
 */
function Sheet({
	issue: loaded,
	team,
	today,
	onOpen,
	onNewStep,
	onOpenPull,
}: { issue: Issue; team: Team; today: Date } & Opening) {
	/** The issue's room, its title and description filled from `loaded` when it opens empty. */
	const live = useLive({ kind: "issue", id: loaded.id }, (doc) => {
		fillText(doc, TITLE, "line", loaded.title);
		fillText(doc, PAGE, "page", shownOf(loaded.description));
	});

	/** The freshest issue, `loaded` or a save's answer shared in the room, and how to share one. */
	const [fresh, answered] = useFresh(live, loaded, IssueSchema);

	/**
	 * What is changed shows at once (changed.ts), held until the app's answer, shared, replaces it;
	 * a refusal toasts and shows the issue as it was.
	 */
	const [issue, show] = useOptimistic(fresh, (now: Issue, change: IssueChange) =>
		changedIssue(now, change, team.labels),
	);

	const title = useLiveText(live, { part: TITLE, format: "line", saved: issue.title });
	const description = useLiveText(live, {
		part: PAGE,
		format: "page",
		saved: shownOf(issue.description),
	});

	/** Saves `change`, sharing the app's answer in the room; a refusal throws, as the route does. */
	const send = async (change: IssueChange) =>
		answered(await api.updateIssue({ key: issue.id, change }));

	/** Shows `change` at once, then saves it, held until the answer; a refusal a toast. */
	const save = (change: IssueChange) =>
		startTransition(async () => {
			show(change);
			await toastFailure(send(change));
		});
	return (
		<div className="flex h-full">
			<div className="min-w-0 flex-1 overflow-y-auto">
				<article
					className="mx-auto flex max-w-3xl flex-col gap-6 px-10 pt-8 pb-16"
					{...quoteSource({
						title: `#${issue.number} ${issue.title}`,
						kind: "issue",
						id: issue.id,
					})}
				>
					<div className="flex flex-col gap-2">
						<ParentLink parent={issue.parent} onOpen={onOpen} />
						<LiveLine
							id={issue.id}
							text={title}
							value={issue.title}
							label="The issue's title"
							required
							save={(written) => send({ title: written })}
							className="text-heading-md text-ink"
						/>
						<Description issue={issue} text={description} send={send} />
					</div>
					<SubIssues
						issue={issue}
						team={team}
						today={today}
						onOpen={onOpen}
						onNew={() => onNewStep(issue.id, projectIdOf(issue))}
					/>
					<Thread noun="issue" events={eventsOf(issue)} talk={issueTalk(issue.id)} team={team} />
				</article>
			</div>
			<Properties issue={issue} team={team} today={today} save={save} onOpenPull={onOpenPull} />
		</div>
	);
}

// The issue it is a step of, above its title, opening in its place when pressed:
// "◔ #12 Launch the hiring series ›"; nothing for a top-level issue.
function ParentLink({
	parent,
	onOpen,
}: {
	parent: IssueBrief | null;
	onOpen: (id: string) => void;
}) {
	if (parent === null) return null;
	return (
		<button
			type="button"
			onClick={() => onOpen(parent.id)}
			className="flex max-w-full cursor-pointer items-center gap-1.5 self-start text-body-sm text-mute hover:text-ink"
		>
			<span className="shrink-0">Sub-issue of</span>
			<StatusIcon status={parent.status} />
			<span className="shrink-0 tabular-nums">#{parent.number}</span>
			<span dir="auto" className="truncate">
				{parent.title}
			</span>
		</button>
	);
}

// The sidebar, Linear's (sidebar.tsx): a Properties card, each property's name beside its value,
// which opens its menu, the pull requests carrying it out last (pulls.tsx), a line each; then
// the ideas it carries out, each opening on Content's board.
function Properties({
	issue,
	team,
	today,
	save,
	onOpenPull,
}: {
	issue: Issue;
	team: Team;
	today: Date;
	save: (change: IssueChange) => void;
	onOpenPull: (pull: Line) => void;
}) {
	return (
		<Sidebar label="The issue's properties">
			<Card title="Properties">
				<Field name="Status">
					<StatusPicker look="row" status={issue.status} onChange={(status) => save({ status })} />
				</Field>
				<Field name="Priority">
					<PriorityPicker
						look="row"
						priority={issue.priority}
						onChange={(priority) => save({ priority })}
					/>
				</Field>
				<Field name="Assignee">
					<AssigneePicker
						look="row"
						assigneeId={issue.assigneeId}
						members={team.members}
						me={team.me}
						onChange={(assigneeId) => save({ assigneeId })}
					/>
				</Field>
				<Field name="Labels">
					<LabelsPicker
						look="row"
						has={issue.labels}
						labels={team.labels}
						onChange={(labelIds) => save({ labelIds })}
					/>
				</Field>
				<Field name="Due date">
					<DuePicker
						look="row"
						dueOn={issue.dueOn}
						today={today}
						onChange={(dueOn) => save({ dueOn })}
					/>
				</Field>
				<Field name="Project">
					<ProjectPicker
						look="row"
						projectId={projectIdOf(issue)}
						known={issue.project}
						onChange={(projectId) => save({ projectId })}
					/>
				</Field>
				<Field name="Parent">
					<ParentPicker look="row" issue={issue} onChange={(parentId) => save({ parentId })} />
				</Field>
				<Field name="Ideas">
					<IdeasPicker look="row" has={issue.ideas} onChange={(ideaIds) => save({ ideaIds })} />
				</Field>
				<Field name="PRs" align="top">
					<IssuePulls issue={issue} onOpen={onOpenPull} />
				</Field>
			</Card>
			<Ideas ideas={issue.ideas} />
		</Sidebar>
	);
}

// The ideas it carries out, a card of their own, each a link opening it on Content's Ideas
// board, its peek open; nothing for none.
//
//   ┌ Ideas ──────────────────────────┐
//   │ 💡 Why we hire slowly            │
//   │ 💡 Our first 100 customers       │
//   └─────────────────────────────────┘
function Ideas({ ideas }: { ideas: Issue["ideas"] }) {
	if (ideas.length === 0) return null;
	return (
		<Card title="Ideas">
			<ul aria-label="Ideas it carries out" className="flex flex-col">
				{ideas.map((idea) => (
					<li key={idea.id}>
						<IdeaLink idea={idea} />
					</li>
				))}
			</ul>
		</Card>
	);
}

function IdeaLink({ idea }: { idea: Issue["ideas"][number] }) {
	return (
		<button
			type="button"
			onClick={() => request({ kind: "idea", id: idea.id, page: "ideas" })}
			className="flex h-7 w-full min-w-0 cursor-pointer items-center gap-1.5 rounded-sm px-2 text-body-sm text-body hover:bg-hairline-soft hover:text-ink"
		>
			<Lightbulb aria-hidden="true" className="size-3.5 shrink-0" />
			<span dir="auto" className="truncate">
				{idea.title}
			</span>
		</button>
	);
}

// The project an issue belongs to, by its id; none for none. A sub-issue made from it starts in
// the same one.
function projectIdOf(issue: Issue): ProjectId | null {
	if (issue.project === null) return null;
	return issue.project.id;
}

// Its sub-issues, Linear's, under the description with no line between: while it has none, a
// quiet "+ Add sub-issues"; else a header with how far they are and "+", then each as a list's
// row, changed where it is and opening in this one's place.
//
//   + Add sub-issues                         Sub-issues  ◔ 1/2                       +
//                                            ---  #43  ●  Write the caption    Oct 26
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
	if (issue.subIssues.total === 0) return <AddFirst onNew={onNew} />;
	return <StepList issue={issue} team={team} today={today} onOpen={onOpen} onNew={onNew} />;
}

// "+ Add sub-issues", for an issue with none, quiet until hovered.
function AddFirst({ onNew }: { onNew: () => void }) {
	return (
		<button
			type="button"
			onClick={onNew}
			className="-ms-2 flex h-8 cursor-pointer items-center gap-1.5 self-start rounded-sm px-2 text-body-sm text-mute transition-colors hover:bg-hairline-soft hover:text-ink"
		>
			<Plus aria-hidden="true" className="size-4" />
			Add sub-issues
		</button>
	);
}

// Its sub-issues under their header.
function StepList({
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
		{ id: (step) => step.id, topics: ISSUE_TOPICS },
	);
	return (
		<section aria-label="Sub-issues" className="flex flex-col">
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
		<ul className="-mx-3 flex flex-col gap-px">
			{steps.data.items.map((step) => (
				<IssueRow key={step.id} issue={step} team={team} today={today} onOpen={onOpen} />
			))}
			<More next={steps.data.next} onMore={onMore}>
				<Skeleton className="mx-3 my-2 h-4 w-1/2" />
			</More>
		</ul>
	);
}

// The description, under the title, saved a moment after each pause; emptied, it is taken off.
// It is written live by everyone with the issue open (`text`, live/text.ts).
function Description({
	issue,
	text,
	send,
}: {
	issue: Issue;
	text: LiveText;
	send: (change: IssueChange) => Promise<void>;
}) {
	const save = useAutosave(async (description: string) => {
		const written = description.trim() === "" ? null : description;
		text.saving(description);
		await send({ description: written });
	}, issue.id);
	return (
		<div className="flex min-h-24 flex-col pt-2">
			<MarkdownEditor
				value={shownOf(issue.description)}
				shared={text.shared}
				onChange={(description) => {
					text.wrote(description);
					save(description);
				}}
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

// An issue's page while it loads: a title and a few lines, beside the sidebar's rows.
function Loading() {
	return (
		<div className="flex h-full">
			<span className="sr-only">Loading the issue</span>
			<div className="mx-auto flex w-full max-w-3xl flex-1 flex-col gap-4 px-10 pt-8">
				<Skeleton className="h-7 w-2/3" />
				<Skeleton className="h-4 w-full" />
				<Skeleton className="h-4 w-5/6" />
			</div>
			<SidebarSkeleton />
		</div>
	);
}
