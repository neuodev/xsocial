import { type Choice, Property, type PropertyLook, PropertySet } from "@xsocial/ui";
import { CalendarDays, CircleUserRound, ListTree, Tag } from "lucide-react";
import type { ReactNode } from "react";

import {
	api,
	attempt,
	ISSUE_PRIORITIES,
	ISSUE_STATUSES,
	type Issue,
	type IssueBrief,
	type IssueLabel,
	type IssuePriority,
	type IssueStatus,
	type Member,
} from "@/api";
import { dueName, duePresets, overdue } from "@/components/issues/days";
import { filterOf, OPEN_STATUSES } from "@/components/issues/grouping";
import { PRIORITY_NAMES, PriorityIcon, STATUS_NAMES, StatusIcon } from "@/components/issues/icons";
import { memberOf, nameOf, ordered } from "@/components/issues/people";
import { useCommand } from "@/hooks/command";

// An issue's properties, each picked from its Linear menu (@xsocial/ui's `Property`): in the
// issue's peek and the new issue's dialog as chips naming what is picked, in a list's row as the
// icon alone (`bare`). Each hands back what is picked; the caller saves it.
//
//   (◔ In Progress) (▮▮▯ High) (j jane) (🏷 Bug, Design) (🗓 Nov 2)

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

// Who has it: no one, or a member, the one asking first. One who left the org shows as no one.
export function AssigneePicker({
	assigneeId,
	members,
	me,
	onChange,
	look,
}: {
	assigneeId: string | null;
	members: Member[];
	// The member asking, listed first.
	me: string | null;
	onChange: (assigneeId: string | null) => void;
	look: PropertyLook;
}) {
	const assignee = memberOf(members, assigneeId);
	const choices: Choice[] = [
		{ value: NOBODY, label: "No assignee", icon: <Nobody /> },
		...ordered(members, me).map((member) => ({
			value: member.userId,
			label: nameOf(member.email),
			icon: <Initial email={member.email} />,
		})),
	];
	return (
		<Property
			aria-label="Assignee"
			placeholder="Assign to…"
			look={look}
			choices={choices}
			value={assignee === null ? NOBODY : assignee.userId}
			onChange={(value) => onChange(value === NOBODY ? null : value)}
			trigger={<Who look={look} assignee={assignee} />}
		/>
	);
}

// Its labels: any of the org's, a new one created from what is typed.
export function LabelsPicker({
	has,
	labels,
	onChange,
}: {
	has: IssueLabel[];
	labels: IssueLabel[];
	onChange: (labelIds: string[]) => void;
}) {
	const chosen = has.map((label) => label.id);
	const choices: Choice[] = labels.map((label) => ({
		value: label.id,
		label: label.name,
		icon: <Dot />,
	}));
	// The label made, then put on with the ones it has.
	function create(name: string) {
		attempt(async () => {
			const label = await api.addIssueLabel(name);
			onChange([...chosen, label.id]);
		});
	}
	return (
		<PropertySet
			aria-label="Labels"
			placeholder="Add labels…"
			look="chip"
			choices={choices}
			values={chosen}
			onChange={onChange}
			create={create}
			trigger={<LabelsNamed has={has} />}
		/>
	);
}

// When it is due: one of Linear's quick days, or none. A day picked otherwise (by the agent)
// stays among them, checked.
export function DuePicker({
	dueOn,
	onChange,
	today,
}: {
	dueOn: string | null;
	onChange: (dueOn: string | null) => void;
	today: Date;
}) {
	const presets: Choice[] = duePresets(today).map((preset) => ({
		value: preset.day,
		label: `${preset.label} · ${dueName(preset.day, today)}`,
		icon: <CalendarDays className="size-3.5" aria-hidden="true" />,
	}));
	const choices: Choice[] = [
		...presets,
		...ownDay(presets, dueOn, today),
		{ value: NEVER, label: "No due date", icon: <Nobody /> },
	];
	return (
		<Property
			aria-label="Due date"
			placeholder="Set due date…"
			look="chip"
			choices={choices}
			value={dueOn === null ? NEVER : dueOn}
			onChange={(value) => onChange(value === NEVER ? null : value)}
			trigger={<Due dueOn={dueOn} today={today} />}
		/>
	);
}

// The issue it is a step of: none, or one of the org's open issues (the first page of them, the
// lists' order), searched by number and title. One the menu doesn't list (a closed parent) stays
// among them, checked. The API refuses a loop or a tree past 5 levels, said in a toast.
export function ParentPicker({
	issue,
	onChange,
}: {
	issue: Issue;
	onChange: (parentId: string | null) => void;
}) {
	const [open] = useCommand(() => api.issues(OPEN_ISSUES, null), "open-issues");
	const candidates = open.state === "ready" ? open.data.items : [];
	const others = candidates.filter((each) => each.id !== issue.id);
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
			look="chip"
			choices={choices}
			value={issue.parent === null ? TOP : issue.parent.id}
			onChange={(value) => onChange(value === TOP ? null : value)}
			trigger={<ParentNamed parent={issue.parent} />}
		/>
	);
}

// The open issues a parent is picked from.
const OPEN_ISSUES = { ...filterOf("all"), statuses: OPEN_STATUSES };

// What stands for "no parent" among the choices, apart from any issue's id.
const TOP = "top";

// The parent the menu doesn't list (closed, or past the first page), as a choice of its own.
function ownParent(listed: Issue[], parent: IssueBrief | null): Choice[] {
	if (parent === null || listed.some((each) => each.id === parent.id)) return [];
	const icon = <StatusIcon status={parent.status} />;
	return [{ value: parent.id, label: `#${parent.number} ${parent.title}`, icon }];
}

// The parent chip: its number, or "Parent" in grey while it has none.
function ParentNamed({ parent }: { parent: IssueBrief | null }) {
	const icon = <ListTree className="size-3.5 shrink-0 text-body" aria-hidden="true" />;
	if (parent === null) {
		return (
			<>
				{icon}
				<span className="text-mute">Parent</span>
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
function Who({ look, assignee }: { look: PropertyLook; assignee: Member | null }) {
	if (assignee === null) {
		return <Named look={look} icon={<Nobody />} name="Assignee" />;
	}
	return (
		<Named look={look} icon={<Initial email={assignee.email} />} name={nameOf(assignee.email)} />
	);
}

// A member's initial on a soft disc, as small as the other properties' icons: "j" for jane.
export function Initial({ email }: { email: string }) {
	return (
		<span
			aria-hidden="true"
			className="flex size-4 shrink-0 items-center justify-center rounded-full bg-hairline text-eyebrow text-body uppercase"
		>
			{nameOf(email).slice(0, 1)}
		</span>
	);
}

function Nobody() {
	return <CircleUserRound className="size-4 shrink-0 text-mute" aria-hidden="true" />;
}

// A label's mark: Linear colours its labels; ours have no colour (docs/issues.md), so a dot.
function Dot() {
	return <span aria-hidden="true" className="size-2 rounded-full bg-mute" />;
}

// The labels chip: their names, or "Labels" in grey while it has none.
function LabelsNamed({ has }: { has: IssueLabel[] }) {
	const icon = <Tag className="size-3.5 shrink-0 text-body" aria-hidden="true" />;
	if (has.length === 0) {
		return (
			<>
				{icon}
				<span className="text-mute">Labels</span>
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

// The due chip: its day's name, red once it has passed, or "Due date" in grey while it has none.
function Due({ dueOn, today }: { dueOn: string | null; today: Date }) {
	const icon = <CalendarDays className="size-3.5 shrink-0 text-body" aria-hidden="true" />;
	if (dueOn === null) {
		return (
			<>
				{icon}
				<span className="text-mute">Due date</span>
			</>
		);
	}
	const late = overdue(dueOn, today) ? "text-error" : "";
	return (
		<>
			{icon}
			<span className={`truncate ${late}`}>{dueName(dueOn, today)}</span>
		</>
	);
}
