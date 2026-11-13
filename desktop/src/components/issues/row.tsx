import { cva } from "class-variance-authority";
import { CalendarDays } from "lucide-react";
import type { ReactNode } from "react";

import { api, type Issue, type IssueChange, type IssueLabel, toastFailure } from "@/api";
import { Viewers } from "@/components/common/viewers";
import { changedIssue } from "@/components/issues/changed";
import { dueName, madeName, overdue } from "@/components/issues/days";
import { ProgressIcon } from "@/components/issues/icons";
import type { Team } from "@/components/issues/people";
import { AssigneePicker, PriorityPicker, StatusPicker } from "@/components/issues/pickers";
import { useHeld } from "@/hooks/optimistic/held";

/** The most labels a row shows before "+2". */
const SHOWN_LABELS = 2;

/**
 * One issue in a list, Linear's row: its priority, number and status, its title and how far its
 * sub-issues are, then at the end its labels, its due day, who has it and when it was made. The
 * priority, status and assignee change from their own menus where they are; anywhere else on the
 * row opens the issue.
 *
 *   ▮▮▯  #42  ◔  Draft the hiring post  ◔ 1/3        (• Writing) (🗓 Nov 2)  (j)  Oct 26
 *
 * The title is the row's button, stretched over the whole row (`after:inset-0`), so the row opens
 * it from the keyboard too; the menus sit above it (`z-10`) to take their own clicks.
 *
 * A change from its menus shows on the row at once (hooks/optimistic/held.ts, changed.ts), until
 * the list loads it again (an issue moved to another status then moves to its group); a refusal
 * toasts and shows the row as it was.
 */
export function IssueRow({
	issue: loaded,
	team,
	today,
	onOpen,
}: {
	issue: Issue;
	team: Team;
	today: Date;
	onOpen: (id: string) => void;
}) {
	const [issue, hold, drop] = useHeld(loaded);

	/** Shows `change` at once, then saves it; a refusal shows the row as it was. */
	async function save(change: IssueChange) {
		hold(changedIssue(issue, change, team.labels));
		const saved = await toastFailure(api.updateIssue({ key: issue.id, change }));
		if (!saved) drop();
	}

	return (
		<li className="relative flex h-9 items-center gap-1.5 rounded-sm px-3 hover:bg-hairline-soft">
			<Above>
				<PriorityPicker
					look="bare"
					priority={issue.priority}
					onChange={(priority) => save({ priority })}
				/>
			</Above>
			<span className="w-11 shrink-0 text-body-sm text-mute tabular-nums">#{issue.number}</span>
			<Above>
				<StatusPicker look="bare" status={issue.status} onChange={(status) => save({ status })} />
			</Above>
			<button
				type="button"
				onClick={() => onOpen(issue.id)}
				className="min-w-0 flex-1 truncate ps-1 text-start text-body-md text-ink outline-none after:absolute after:inset-0 focus-visible:after:outline-2 focus-visible:after:outline-link"
			>
				{issue.title}
			</button>
			<Viewers item={{ kind: "issue", id: issue.id }} size="xs" />
			<Steps done={issue.subIssues.done} total={issue.subIssues.total} />
			<Labels labels={issue.labels} />
			<Due dueOn={issue.dueOn} today={today} />
			<Above>
				<AssigneePicker
					look="bare"
					assigneeId={issue.assigneeId}
					members={team.members}
					me={team.me}
					onChange={(assigneeId) => save({ assigneeId })}
				/>
			</Above>
			<span className="w-14 shrink-0 text-end text-body-sm text-mute">
				{madeName(issue.createdAt, today)}
			</span>
		</li>
	);
}

/** How far its sub-issues are, after its title: "◔ 1/3"; nothing for an issue without any. */
export function Steps({ done, total }: { done: number; total: number }) {
	if (total === 0) return null;
	return (
		<span className="flex shrink-0 items-center gap-1 text-body-sm text-mute tabular-nums">
			<ProgressIcon done={done} total={total} />
			{done}/{total}
		</span>
	);
}

/** What takes its own clicks on a row, over its stretched title. */
function Above({ children }: { children: ReactNode }) {
	return <span className="relative z-10 flex">{children}</span>;
}

/**
 * The row's labels, as Linear's hairline pills with their dot, the first two and how many more.
 *
 *   4 labels → 4 − 2 = 2 more: (• Writing) (• Hiring) +2
 */
function Labels({ labels }: { labels: IssueLabel[] }) {
	if (labels.length === 0) return null;

	/** How many labels the row leaves out, said as "+2"; none or fewer when all show. */
	const rest = labels.length - SHOWN_LABELS;

	return (
		<span className="flex shrink-0 items-center gap-1">
			{labels.slice(0, SHOWN_LABELS).map((label) => (
				<LabelPill key={label.id} name={label.name} />
			))}
			<MoreLabels count={rest} />
		</span>
	);
}

/** One label, a hairline pill with its dot: "(• Writing)", a long name cut short with "…". */
function LabelPill({ name }: { name: string }) {
	return (
		<span className="flex h-6 max-w-32 items-center gap-1.5 rounded-full border border-hairline px-2 text-body-sm text-body">
			<span aria-hidden="true" className="size-2 shrink-0 rounded-full bg-mute" />
			<span dir="auto" className="truncate">
				{name}
			</span>
		</span>
	);
}

/** How many labels the row leaves out, "+2"; nothing when it shows them all. */
function MoreLabels({ count }: { count: number }) {
	if (count <= 0) return null;
	return <span className="text-body-sm text-mute">+{count}</span>;
}

/** A due day's pill, its text red once the day has passed. */
const duePill = cva(
	"flex h-6 shrink-0 items-center gap-1 rounded-full border border-hairline px-2 text-body-sm",
	{
		variants: {
			overdue: {
				true: "text-error",
				false: "text-body",
			},
		},
	},
);

/** When it is due, as a pill, red once the day has passed; nothing without a due day. */
function Due({ dueOn, today }: { dueOn: string | null; today: Date }) {
	if (dueOn === null) return null;
	return (
		<span className={duePill({ overdue: overdue(dueOn, today) })}>
			<CalendarDays className="size-3.5" aria-hidden="true" />
			{dueName(dueOn, today)}
		</span>
	);
}
