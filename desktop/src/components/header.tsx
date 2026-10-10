import type { Status } from "@/api";
import { Logo } from "@/components/logo";
import type { Loaded } from "@/hooks/command";

export const TABS = ["activity", "proposals", "leads", "runs", "settings"] as const;
export type Tab = (typeof TABS)[number];

const TAB_LABELS: Record<Tab, string> = {
	activity: "Activity",
	proposals: "Proposals",
	leads: "Leads",
	runs: "Runs",
	settings: "Settings",
};

// The nav bar: the wordmark and the screens, with their counts. Where the monitor stands, and
// Run now, are on the Runs screen.
export function Header({
	tab,
	onTab,
	status,
}: {
	tab: Tab;
	onTab: (tab: Tab) => void;
	status: Loaded<Status>;
}) {
	return (
		<header className="sticky top-0 z-10 flex items-center gap-6 border-hairline border-b bg-canvas px-6 py-3">
			<Logo />
			<nav className="flex gap-1">
				{TABS.map((item) => (
					<TabLink
						key={item}
						tab={item}
						active={item === tab}
						count={tabCount(item, status)}
						onTab={onTab}
					/>
				))}
			</nav>
		</header>
	);
}

// A tab's number, and what it counts, for screen readers: "3 new". `calls` marks a number that
// asks for the user's attention when it is above zero.
type TabCount = { value: number; means: string; calls: boolean };

// The number a tab shows: on Activity, the activities the user has not seen; on Proposals, the
// proposals waiting for their review; on Leads, how many are monitored. None on Runs and
// Settings, or while the status loads.
function tabCount(tab: Tab, status: Loaded<Status>): TabCount | null {
	if (status.state !== "ready") return null;
	const { unseenActivities, toReview, leads } = status.data;
	if (tab === "activity") return { value: unseenActivities, means: "new", calls: true };
	if (tab === "proposals") return { value: toReview, means: "to review", calls: true };
	if (tab === "leads") return { value: leads, means: "monitored", calls: false };
	return null;
}

function TabLink({
	tab,
	active,
	count,
	onTab,
}: {
	tab: Tab;
	active: boolean;
	count: TabCount | null;
	onTab: (tab: Tab) => void;
}) {
	// Selected one grey step darker than hovered, so the two never look alike.
	const color = active ? "bg-hairline text-ink" : "text-body hover:bg-hairline-soft hover:text-ink";
	const current = active ? "page" : undefined;
	return (
		<button
			type="button"
			aria-current={current}
			className={`flex cursor-pointer items-center gap-2 rounded-full px-3 py-2 text-body-md transition-colors ${color}`}
			onClick={() => onTab(tab)}
		>
			{TAB_LABELS[tab]}
			<Count count={count} />
		</button>
	);
}

// "12", or "99+" past 99, read to screen readers as "12 new". On the accent blue DESIGN.md keeps
// for what is active when it calls for the user (something new, something to review); otherwise
// on the soft grey, as a plain total or a zero.
//
// | tab       | value | looks |
// | --------- | ----- | ----- |
// | Activity  | 3     | blue  |
// | Activity  | 0     | grey  |
// | Leads     | 12    | grey  |
function Count({ count }: { count: TabCount | null }) {
	if (count === null) return null;
	const shown = count.value > 99 ? "99+" : String(count.value);
	const colors =
		count.calls && count.value > 0 ? "bg-link text-on-primary" : "bg-hairline-soft text-mute";
	return (
		<span className={`min-w-5 rounded-full px-1.5 text-center text-eyebrow ${colors}`}>
			{shown}
			<span className="sr-only"> {count.means}</span>
		</span>
	);
}
