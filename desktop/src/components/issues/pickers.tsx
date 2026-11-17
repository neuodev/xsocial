import {
	type IdeaId,
	type IssueId,
	type IssueLabelId,
	IssueLabelIdSchema,
	type ProjectId,
	type UserId,
} from "@xsocial/common";
import { type Choice, Property, type PropertyLook, PropertySet } from "@xsocial/ui";
import { Box, CalendarDays, CircleUserRound, Lightbulb, ListTree, Tag } from "lucide-react";
import type { ReactNode } from "react";

import {
	api,
	ISSUE_PRIORITIES,
	ISSUE_STATUSES,
	type Issue,
	type IssueBrief,
	type IssueLabel,
	type IssuePriority,
	type IssueStatus,
	type Member,
	PROJECT_STATUSES,
	type Project,
	type ProjectBrief,
	type ProjectStatus,
	toastFailure,
} from "@/api";
import { summary } from "@/components/content/board";
import { dueName, duePresets, overdue } from "@/components/issues/days";
import { filterOf, OPEN_STATUSES } from "@/components/issues/grouping";
import {
	PRIORITY_NAMES,
	PROJECT_STATUS_NAMES,
	PriorityIcon,
	ProjectStatusIcon,
	STATUS_NAMES,
	StatusIcon,
} from "@/components/issues/icons";
import { memberOf, nameOf, ordered } from "@/components/issues/people";
import { MemberAvatar } from "@/components/org/avatar";
import { useCommand } from "@/hooks/command";
import { useHeld } from "@/hooks/optimistic/held";

// An issue's properties, each picked from its Linear menu (@xsocial/ui's `Property`): in the new
// issue's dialog as chips naming what is picked, in an issue's page as its sidebar's rows (`row`),
// in a list's row as the icon alone (`bare`). Each hands back what is picked; the caller saves it.
//
//   (◔ In Progress) (▮▮▯ High) (j jane) (🏷 Bug, Design) (🗓 Nov 2)

// What a property with nothing set says, in grey: its name on a chip ("Labels", "Lead"); "Add …"
// on a sidebar's row, where its name is already beside it ("Lead   Add lead").
function emptyOf(look: PropertyLook, name: string): string {
	if (look === "row") return `Add ${name.toLowerCase()}`;
	return name;
}

// What stands for "no one" and "no day" among the choices, apart from any member's id (a UUID)
// and any day ("2026-11-02").
const NOBODY = "nobody";
const NEVER = "never";

export function StatusPicker({
	status,
	onChange,
	look,
}: {
	status: IssueStatus;
	onChange: (status: IssueStatus) => void;
	look: PropertyLook;
}) {
	const choices: Choice[] = ISSUE_STATUSES.map((each) => ({
		value: each,
		label: STATUS_NAMES[each],
		icon: <StatusIcon status={each} />,
	}));
	return (
		<Property
			aria-label="Status"
			placeholder="Change status…"
			look={look}
			choices={choices}
			value={status}
			onChange={(value) => {
				const picked = ISSUE_STATUSES.find((each) => each === value);
				if (picked !== undefined) onChange(picked);
			}}
			trigger={
				<Named look={look} icon={<StatusIcon status={status} />} name={STATUS_NAMES[status]} />
			}
		/>
	);
}

export function PriorityPicker({
	priority,
	onChange,
	look,
}: {
	priority: IssuePriority;
	onChange: (priority: IssuePriority) => void;
	look: PropertyLook;
}) {
	const choices: Choice[] = ISSUE_PRIORITIES.map((each) => ({
		value: each,
		label: PRIORITY_NAMES[each],
		icon: <PriorityIcon priority={each} />,
	}));
	return (
		<Property
			aria-label="Priority"
			placeholder="Set priority…"
			look={look}
			choices={choices}
			value={priority}
			onChange={(value) => {
				const picked = ISSUE_PRIORITIES.find((each) => each === value);
				if (picked !== undefined) onChange(picked);
			}}
			trigger={
				<Named
					look={look}
					icon={<PriorityIcon priority={priority} />}
					name={PRIORITY_NAMES[priority]}
				/>
			}
		/>
	);
}

// What a member is to what they are picked for: an issue's assignee, a project's lead, by the
// words their menu says.
const KINDS = {
	assignee: { label: "Assignee", placeholder: "Assign to…", none: "No assignee" },
	lead: { label: "Lead", placeholder: "Set project lead…", none: "No lead" },
} as const;

export type Kind = keyof typeof KINDS;

// Who has it (an issue's assignee) or leads it (a project's lead): no one, or a member, the one
// asking first. One who left the org shows as no one.
export function AssigneePicker({
	assigneeId,
	members,
	me,
	onChange,
	look,
	kind = "assignee",
}: {
	assigneeId: UserId | null;
	members: Member[];
	// The member asking, listed first.
	me: UserId | null;
	onChange: (assigneeId: UserId | null) => void;
	look: PropertyLook;
	kind?: Kind;
}) {
	const words = KINDS[kind];
	const assignee = memberOf(members, assigneeId);

	/** The member picked by their menu value, their id; no one for "No assignee", or one gone. */
	function pick(value: string) {
		const picked = members.find((member) => member.userId === value);
		if (picked === undefined) return onChange(null);
		onChange(picked.userId);
	}
	const choices: Choice[] = [
		{ value: NOBODY, label: words.none, icon: <Nobody /> },
		...ordered(members, me).map((member) => ({
			value: member.userId,
			label: nameOf(member),
			icon: <MemberAvatar member={member} size="xs" />,
		})),
	];
	return (
		<Property
			aria-label={words.label}
			placeholder={words.placeholder}
			look={look}
			choices={choices}
			value={assignee === null ? NOBODY : assignee.userId}
			onChange={pick}
			trigger={<Who look={look} assignee={assignee} empty={emptyOf(look, words.label)} />}
		/>
	);
}

/**
 * Its labels: any of the org's, a new one created from what is typed. A label created shows on it,
 * checked, at once (hooks/optimistic/held.ts), until the labels load again; the app makes it,
 * then it goes on with the ones it has. A refusal toasts and takes it off.
 */
export function LabelsPicker({
	has,
	labels,
	onChange,
	look = "chip",
}: {
	/** The labels it has, checked in the menu. */
	has: IssueLabel[];
	/** The org's labels, the menu's choices. */
	labels: IssueLabel[];
	/** Hands back the ids of the labels it has once picked. */
	onChange: (labelIds: IssueLabelId[]) => void;
	look?: PropertyLook;
}) {
	/** The labels it has as shown: `has`, with one just created on it until `has` loads again. */
	const [checked, holdChecked, dropChecked] = useHeld(has);

	/** The org's labels as shown: `labels`, with one just created until `labels` loads again. */
	const [listed, holdListed, dropListed] = useHeld(labels);

	const chosen = has.map((label) => label.id);
	const choices: Choice[] = listed.map((label) => ({
		value: label.id,
		label: label.name,
		icon: <Dot />,
	}));

	/** Shows the label `name` made and checked at once; then makes it and puts it on. */
	async function create(name: string) {
		/** The label as it shows until the app has made it: `pending:Bug` for "Bug". */
		const pending: IssueLabel = {
			id: IssueLabelIdSchema.parse(`pending:${name}`),
			name,
			createdAt: Date.now(),
		};
		holdListed([...labels, pending]);
		holdChecked([...has, pending]);

		/** Adds the label `name` to the org and puts it on with the ones it has. */
		async function addLabel() {
			const made = await api.addIssueLabel(name);
			onChange([...chosen, made.id]);
		}

		/** Refused, the label shown at once goes from the menu and the issue. */
		const added = await toastFailure(addLabel());
		if (added) return;
		dropListed();
		dropChecked();
	}

	/** The labels checked in the menu, by their values, as the org's labels' ids. */
	function pick(values: string[]) {
		onChange(labels.filter((label) => values.includes(label.id)).map((label) => label.id));
	}

	return (
		<PropertySet
			aria-label="Labels"
			placeholder="Add labels…"
			look={look}
			choices={choices}
			values={checked.map((label) => label.id)}
			onChange={pick}
			create={create}
			trigger={<LabelsNamed has={checked} empty={emptyOf(look, "Labels")} />}
		/>
	);
}

// When it is due: one of Linear's quick days, or none, red once passed.
export function DuePicker({
	dueOn,
	onChange,
	today,
	look = "chip",
}: {
	dueOn: string | null;
	onChange: (dueOn: string | null) => void;
	today: Date;
	look?: PropertyLook;
}) {
	return (
		<DayPicker day={dueOn} onChange={onChange} today={today} what={DAYS.due} look={look} lateful />
	);
}

// The days a picker picks, by the words its menu says: an issue's due day, a project's start and
// target.
export const DAYS = {
	due: { label: "Due date", placeholder: "Set due date…", none: "No due date" },
	start: { label: "Start date", placeholder: "Set start date…", none: "No start date" },
	target: { label: "Target date", placeholder: "Set target date…", none: "No target date" },
} as const;

type Day = (typeof DAYS)[keyof typeof DAYS];

// A day: one of Linear's quick days, or none. A day picked otherwise (by the agent) stays among
// them, checked. `lateful`: once passed, it shows red (a due day; a start never does).
export function DayPicker({
	day,
	onChange,
	today,
	what,
	lateful = false,
	look = "chip",
}: {
	day: string | null;
	onChange: (day: string | null) => void;
	today: Date;
	what: Day;
	lateful?: boolean;
	look?: PropertyLook;
}) {
	const presets: Choice[] = duePresets(today).map((preset) => ({
		value: preset.day,
		label: `${preset.label} · ${dueName(preset.day, today)}`,
		icon: <CalendarDays className="size-3.5" aria-hidden="true" />,
	}));
	const choices: Choice[] = [
		...presets,
		...ownDay(presets, day, today),
		{ value: NEVER, label: what.none, icon: <Nobody /> },
	];
	return (
		<Property
			aria-label={what.label}
			placeholder={what.placeholder}
			look={look}
			choices={choices}
			value={day === null ? NEVER : day}
			onChange={(value) => onChange(value === NEVER ? null : value)}
			trigger={
				<Dated day={day} today={today} empty={emptyOf(look, what.label)} lateful={lateful} />
			}
		/>
	);
}

// The project it belongs to: none, or one of the org's projects (the first page of them, by
// status then name). `projectId` is the one picked; `known`, its brief when the caller has it (an
// issue names its project), so one the menu doesn't list still shows, checked.
export function ProjectPicker({
	projectId,
	known,
	onChange,
	look = "chip",
}: {
	projectId: ProjectId | null;
	known: ProjectBrief | null;
	onChange: (projectId: ProjectId | null) => void;
	look?: PropertyLook;
}) {
	const [projects] = useCommand(() => api.projects([], null), "projects", {
		topics: ["projects"],
	});
	const listed = projects.state === "ready" ? projects.data.items : [];
	const project = briefOf(listed, projectId, known);

	/** The project picked by its menu value, its id; none for "No project". */
	function pick(value: string) {
		const picked = [...listed, ...knownOf(known)].find((each) => each.id === value);
		if (picked === undefined) return onChange(null);
		onChange(picked.id);
	}
	const choices: Choice[] = [
		{ value: NO_PROJECT, label: "No project", icon: <Nobody /> },
		...ownProject(listed, project),
		...listed.map((each) => ({
			value: each.id,
			label: each.name,
			icon: <ProjectStatusIcon status={each.status} />,
		})),
	];
	return (
		<Property
			aria-label="Project"
			placeholder="Add to project…"
			look={look}
			choices={choices}
			value={project === null ? NO_PROJECT : project.id}
			onChange={pick}
			trigger={<ProjectNamed project={project} empty={emptyOf(look, "Project")} />}
		/>
	);
}

// The picked project's brief: from the projects listed, else the one known; none for none (or one
// not loaded yet).
function briefOf(
	listed: Project[],
	projectId: ProjectId | null,
	known: ProjectBrief | null,
): ProjectBrief | null {
	if (projectId === null) return null;
	const found = listed.find((each) => each.id === projectId);
	if (found !== undefined) return { id: found.id, name: found.name, status: found.status };
	if (known !== null && known.id === projectId) return known;
	return null;
}

// What stands for "no project" among the choices, apart from any project's id.
const NO_PROJECT = "no-project";

// The project the caller knows, as a list: it alone, or none.
function knownOf(known: ProjectBrief | null): ProjectBrief[] {
	if (known === null) return [];
	return [known];
}

// The project the menu doesn't list (past the first page), as a choice of its own.
function ownProject(listed: Project[], project: ProjectBrief | null): Choice[] {
	if (project === null || listed.some((each) => each.id === project.id)) return [];
	const icon = <ProjectStatusIcon status={project.status} />;
	return [{ value: project.id, label: project.name, icon }];
}

// The project chip: its name, or what it says while it has none (`empty`, "Project") in grey.
function ProjectNamed({ project, empty }: { project: ProjectBrief | null; empty: string }) {
	const icon = <Box className="size-3.5 shrink-0 text-body" aria-hidden="true" />;
	if (project === null) {
		return (
			<>
				{icon}
				<span className="text-mute">{empty}</span>
			</>
		);
	}
	return (
		<>
			{icon}
			<span className="truncate">{project.name}</span>
		</>
	);
}

// Where a project stands, from its menu.
export function ProjectStatusPicker({
	status,
	onChange,
	look = "chip",
}: {
	status: ProjectStatus;
	onChange: (status: ProjectStatus) => void;
	look?: PropertyLook;
}) {
	const choices: Choice[] = PROJECT_STATUSES.map((each) => ({
		value: each,
		label: PROJECT_STATUS_NAMES[each],
		icon: <ProjectStatusIcon status={each} />,
	}));
	return (
		<Property
			aria-label="Status"
			placeholder="Change status…"
			look={look}
			choices={choices}
			value={status}
			onChange={(value) => {
				const picked = PROJECT_STATUSES.find((each) => each === value);
				if (picked !== undefined) onChange(picked);
			}}
			trigger={
				<Named
					look={look}
					icon={<ProjectStatusIcon status={status} />}
					name={PROJECT_STATUS_NAMES[status]}
				/>
			}
		/>
	);
}

// The ideas it carries out: any of the org's (the board's first page of them, by their first
// line), picked and unpicked in one menu. One linked the menu doesn't list stays among them.
export function IdeasPicker({
	has,
	onChange,
	look = "chip",
}: {
	has: IdeaTitle[];
	onChange: (ideaIds: IdeaId[]) => void;
	look?: PropertyLook;
}) {
	const [ideas] = useCommand(() => api.ideas(EVERY_IDEA, null), "ideas-to-link", {
		topics: ["ideas"],
	});
	const listed = ideas.state === "ready" ? ideas.data.items : [];
	const icon = <Lightbulb className="size-3.5" aria-hidden="true" />;
	const unlisted = has.filter((idea) => !listed.some((each) => each.id === idea.id));

	/** The ideas checked in the menu, by their values, as their ids. */
	function pick(values: string[]) {
		const offered = [...unlisted.map((idea) => idea.id), ...listed.map((idea) => idea.id)];
		onChange(offered.filter((id) => values.includes(id)));
	}
	const choices: Choice[] = [
		...unlisted.map((idea) => ({ value: idea.id, label: idea.title, icon })),
		...listed.map((idea) => ({ value: idea.id, label: summary(idea.body), icon })),
	];
	return (
		<PropertySet
			aria-label="Ideas"
			placeholder="Link ideas…"
			look={look}
			choices={choices}
			values={has.map((idea) => idea.id)}
			onChange={pick}
			trigger={<IdeasNamed count={has.length} empty={emptyOf(look, "Ideas")} />}
		/>
	);
}

// An idea an issue names: its id and its first line.
type IdeaTitle = { id: IdeaId; title: string };

// Every idea on the board, in its order.
const EVERY_IDEA = { group: null, tag: null, search: null };

// The ideas chip: how many it carries out, or what it says while none (`empty`, "Ideas") in grey.
function IdeasNamed({ count, empty }: { count: number; empty: string }) {
	const icon = <Lightbulb className="size-3.5 shrink-0 text-body" aria-hidden="true" />;
	if (count === 0) {
		return (
			<>
				{icon}
				<span className="text-mute">{empty}</span>
			</>
		);
	}
	return (
		<>
			{icon}
			<span className="tabular-nums">
				{count} {count === 1 ? "idea" : "ideas"}
			</span>
		</>
	);
}

// The issue it is a step of: none, or one of the org's open issues (the first page of them, the
// lists' order), searched by number and title. One the menu doesn't list (a closed parent) stays
// among them, checked. The API refuses a loop or a tree past 5 levels, said in a toast.
export function ParentPicker({
	issue,
	onChange,
	look = "chip",
}: {
	issue: Issue;
	onChange: (parentId: IssueId | null) => void;
	look?: PropertyLook;
}) {
	const [openIssues] = useCommand(() => api.issues(OPEN_ISSUES, null), "open-issues", {
		topics: ["issues"],
	});
	const candidates = openIssues.state === "ready" ? openIssues.data.items : [];
	const others = candidates.filter((each) => each.id !== issue.id);

	/** The issue picked by its menu value, its id; none for "No parent issue". */
	function pick(value: string) {
		const parents = [...others, ...parentOf(issue)];
		const picked = parents.find((each) => each.id === value);
		if (picked === undefined) return onChange(null);
		onChange(picked.id);
	}
	const choices: Choice[] = [
		{ value: TOP, label: "No parent issue", icon: <Nobody /> },
		...ownParent(others, issue.parent),
		...others.map((each) => ({
			value: each.id,
			label: `#${each.number} ${each.title}`,
			icon: <StatusIcon status={each.status} />,
		})),
	];
	return (
		<Property
			aria-label="Parent issue"
			placeholder="Set parent issue…"
			look={look}
			choices={choices}
			value={issue.parent === null ? TOP : issue.parent.id}
			onChange={pick}
			trigger={<ParentNamed parent={issue.parent} empty={emptyOf(look, "Parent")} />}
		/>
	);
}

// The open issues a parent is picked from.
const OPEN_ISSUES = { ...filterOf("all"), statuses: OPEN_STATUSES };

// What stands for "no parent" among the choices, apart from any issue's id.
const TOP = "top";

// The issue's parent as a list: it alone, or none.
function parentOf(issue: Issue): IssueBrief[] {
	if (issue.parent === null) return [];
	return [issue.parent];
}

// The parent the menu doesn't list (closed, or past the first page), as a choice of its own.
function ownParent(listed: Issue[], parent: IssueBrief | null): Choice[] {
	if (parent === null || listed.some((each) => each.id === parent.id)) return [];
	const icon = <StatusIcon status={parent.status} />;
	return [{ value: parent.id, label: `#${parent.number} ${parent.title}`, icon }];
}

// The parent chip: its number, or what it says while it has none (`empty`, "Parent") in grey.
function ParentNamed({ parent, empty }: { parent: IssueBrief | null; empty: string }) {
	const icon = <ListTree className="size-3.5 shrink-0 text-body" aria-hidden="true" />;
	if (parent === null) {
		return (
			<>
				{icon}
				<span className="text-mute">{empty}</span>
			</>
		);
	}
	return (
		<>
			{icon}
			<span className="tabular-nums">#{parent.number}</span>
		</>
	);
}

// A due day none of the presets is, as a choice of its own, so the menu shows it checked.
function ownDay(presets: Choice[], dueOn: string | null, today: Date): Choice[] {
	if (dueOn === null || presets.some((preset) => preset.value === dueOn)) return [];
	const icon = <CalendarDays className="size-3.5" aria-hidden="true" />;
	return [{ value: dueOn, label: dueName(dueOn, today), icon }];
}

// A chip's icon and name; the icon alone, bare.
function Named({ look, icon, name }: { look: PropertyLook; icon: ReactNode; name: string }) {
	if (look === "bare") return icon;
	return (
		<>
			{icon}
			<span className="truncate">{name}</span>
		</>
	);
}

// Who has it: their initial and name, or a dashed figure and "Assignee" for no one.
function Who({
	look,
	assignee,
	empty,
}: {
	look: PropertyLook;
	assignee: Member | null;
	// What they are to it, in grey while there is no one: "Assignee", "Lead".
	empty: string;
}) {
	if (assignee === null) {
		return <Named look={look} icon={<Nobody />} name={empty} />;
	}
	return (
		<Named
			look={look}
			icon={<MemberAvatar member={assignee} size="xs" />}
			name={nameOf(assignee)}
		/>
	);
}

function Nobody() {
	return <CircleUserRound className="size-4 shrink-0 text-mute" aria-hidden="true" />;
}

// A label's mark: Linear colours its labels; ours have no colour (docs/issues.md), so a dot.
function Dot() {
	return <span aria-hidden="true" className="size-2 rounded-full bg-mute" />;
}

// The labels chip: their names, or what it says while it has none (`empty`, "Labels") in grey.
function LabelsNamed({ has, empty }: { has: IssueLabel[]; empty: string }) {
	const icon = <Tag className="size-3.5 shrink-0 text-body" aria-hidden="true" />;
	if (has.length === 0) {
		return (
			<>
				{icon}
				<span className="text-mute">{empty}</span>
			</>
		);
	}
	return (
		<>
			{icon}
			<span className="truncate">{has.map((label) => label.name).join(", ")}</span>
		</>
	);
}

// A day's chip: its name, red once a due day has passed, or what it is ("Due date") in grey while
// it has none.
function Dated({
	day,
	today,
	empty,
	lateful,
}: {
	day: string | null;
	today: Date;
	// What it says in grey while it has no day: "Due date", "Target date".
	empty: string;
	lateful: boolean;
}) {
	const icon = <CalendarDays className="size-3.5 shrink-0 text-body" aria-hidden="true" />;
	if (day === null) {
		return (
			<>
				{icon}
				<span className="text-mute">{empty}</span>
			</>
		);
	}
	const late = lateful && overdue(day, today) ? "text-error" : "";
	return (
		<>
			{icon}
			<span className={`truncate ${late}`}>{dueName(day, today)}</span>
		</>
	);
}
