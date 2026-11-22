import type { MemberVisits } from "@xsocial/common";
import { Meter, Tooltip } from "@xsocial/ui";
import { cva } from "class-variance-authority";

import type { Status } from "@/api";
import { describeAgainstLimit, sumSources } from "@/components/settings/profiles";
import type { Loaded } from "@/hooks/command";

/**
 * The profiles the member's LinkedIn account viewed today, at the sidebar's foot
 * (docs/visits.md §6), so the window warns as the side panel's strip does: the `Meter` ring and
 * the day's count against its limit, a row like the sidebar's own, coloured by the worst level.
 * Pressed, it opens Settings → LinkedIn health. Collapsed, the ring alone, its count in its
 * tooltip. Nothing while the status loads or holds no visits.
 *
 *     ◔ 134 / 200 profiles today
 */
export function ProfilesMeter({
	status,
	collapsed,
	onOpen,
}: {
	status: Loaded<Status>;
	/** Whether the sidebar is collapsed to its icons. */
	collapsed: boolean;
	/** Opens Settings → LinkedIn health. */
	onOpen: () => void;
}) {
	if (status.state !== "ready" || status.data.visits === null) return null;
	const visits = status.data.visits;
	const today = visits.profiles.day;
	const todayText = `${describeAgainstLimit({ count: sumSources(today), limit: visits.limits.day })} profiles today`;
	return (
		<Tooltip label={todayText} hint={describeMeterHint(visits)} side="right">
			<button
				type="button"
				aria-label={todayText}
				onClick={onOpen}
				className={meterRow({ level: visits.levels.worst })}
			>
				<Meter
					counts={{ xsocial: today.xsocial, own: today.own, limit: visits.limits.day }}
					level={visits.levels.worst}
					label={todayText}
				/>
				<MeterLabel text={todayText} collapsed={collapsed} />
			</button>
		</Tooltip>
	);
}

/**
 * The row's look, as the sidebar's screen rows, its text coloured by the worst level: the
 * sidebar's body grey while calm, the warning's deep amber near a limit, danger over one.
 */
const meterRow = cva(
	"flex h-7 w-full cursor-pointer items-center gap-2 rounded-card px-2 text-label-sm tabular-nums transition-colors hover:bg-hairline-soft",
	{
		variants: {
			level: {
				calm: "text-body hover:text-ink",
				near: "text-warning-deep",
				over: "text-danger",
			},
		},
	},
);

/** The day's count beside the ring; nothing while the sidebar is collapsed. */
function MeterLabel({ text, collapsed }: { text: string; collapsed: boolean }) {
	if (collapsed) return null;
	return <span className="min-w-0 truncate">{text}</span>;
}

/**
 * Describes the tooltip's line: near or over a limit, to view fewer profiles; else where the
 * row leads.
 */
function describeMeterHint(visits: MemberVisits): string {
	if (visits.levels.worst === "calm") return "Opens LinkedIn health in Settings.";
	return "LinkedIn may warn you: view fewer profiles for a while.";
}
