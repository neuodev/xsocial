import { api, attempt, type Status } from "@/api";
import { Button } from "@/components/common/button";
import { Skeleton } from "@/components/common/skeleton";
import { Logo } from "@/components/logo";
import { clock, upcoming } from "@/format";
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

// The nav bar: the wordmark, the screens, and where the monitor stands with its Run now button.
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
			<div className="ms-auto flex items-center gap-3">
				<MonitorState status={status} />
				<RunNow status={status} />
			</div>
		</header>
	);
}

// The number a tab shows: on Activity, the activities the user has not seen; on Proposals, the
// proposals waiting for their review. Zero, while loading or for any other tab: no number.
function tabCount(tab: Tab, status: Loaded<Status>): number {
	if (status.state !== "ready") return 0;
	if (tab === "activity") return status.data.unseenActivities;
	if (tab === "proposals") return status.data.toReview;
	return 0;
}

function TabLink({
	tab,
	active,
	count,
	onTab,
}: {
	tab: Tab;
	active: boolean;
	count: number;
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

// "12", or "99+" past 99, on the accent blue DESIGN.md keeps for what is active; read to screen
// readers as "12 new".
function Count({ count }: { count: number }) {
	if (count === 0) return null;
	const shown = count > 99 ? "99+" : String(count);
	return (
		<span className="min-w-5 rounded-full bg-link px-1.5 text-center text-eyebrow text-on-primary">
			{shown}
			<span className="sr-only"> new</span>
		</span>
	);
}

// "Running since 8:00 AM" during a run, otherwise when the next scheduled run is. Nothing when
// the status could not load: its toast says why.
function MonitorState({ status }: { status: Loaded<Status> }) {
	if (status.state === "loading") return <Skeleton className="h-4 w-32" />;
	if (status.state === "failed") return null;

	const { running, nextRunAt } = status.data;
	if (running) {
		return (
			<span className="flex items-center gap-2 text-body-sm text-ink">
				<span className="size-2 animate-pulse rounded-full bg-link" />
				Running since {clock(running.startedAt)}
			</span>
		);
	}
	if (nextRunAt === null) return null;
	return <span className="text-body-sm text-mute">Next run {upcoming(nextRunAt)}</span>;
}

// Starts a run now; a toast says why when it cannot (no token, no leads).
function RunNow({ status }: { status: Loaded<Status> }) {
	const running = status.state === "ready" && status.data.running !== null;
	return (
		<Button variant="primary" disabled={running} onClick={() => attempt(api.runNow)}>
			Run now
		</Button>
	);
}
