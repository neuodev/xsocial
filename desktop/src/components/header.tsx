import { useState } from "react";

import { api, attempt, type Status } from "@/api";
import { Button } from "@/components/common/button";
import { Skeleton } from "@/components/common/skeleton";
import { Logo } from "@/components/logo";
import { clock, upcoming } from "@/format";
import type { Loaded } from "@/hooks/command";

export const TABS = ["activity", "leads", "runs", "settings"] as const;
export type Tab = (typeof TABS)[number];

const TAB_LABELS: Record<Tab, string> = {
	activity: "Activity",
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
					<TabLink key={item} tab={item} active={item === tab} onTab={onTab} />
				))}
			</nav>
			<div className="ms-auto flex items-center gap-3">
				<MonitorState status={status} />
				<RunNow status={status} />
			</div>
		</header>
	);
}

function TabLink({ tab, active, onTab }: { tab: Tab; active: boolean; onTab: (tab: Tab) => void }) {
	// Selected one grey step darker than hovered, so the two never look alike.
	const color = active ? "bg-hairline text-ink" : "text-body hover:bg-hairline-soft hover:text-ink";
	const current = active ? "page" : undefined;
	return (
		<button
			type="button"
			aria-current={current}
			className={`rounded-full px-3 py-2 text-body-md transition-colors ${color}`}
			onClick={() => onTab(tab)}
		>
			{TAB_LABELS[tab]}
		</button>
	);
}

// "Running since 8:00 AM" during a run, otherwise when the next scheduled run is.
function MonitorState({ status }: { status: Loaded<Status> }) {
	if (status.state === "loading") return <Skeleton className="h-4 w-32" />;
	if (status.state === "failed")
		return <span className="text-body-sm text-error">{status.error}</span>;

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

// Starts a run now; says why when it cannot (no token, no leads).
function RunNow({ status }: { status: Loaded<Status> }) {
	const [error, setError] = useState<string | null>(null);
	const running = status.state === "ready" && status.data.running !== null;

	async function run() {
		setError(await attempt(api.runNow));
	}

	return (
		<div className="flex items-center gap-3">
			<RunError error={error} />
			<Button variant="primary" disabled={running} onClick={run}>
				Run now
			</Button>
		</div>
	);
}

function RunError({ error }: { error: string | null }) {
	if (error === null) return null;
	return (
		<span role="alert" className="text-body-sm text-error">
			{error}
		</span>
	);
}
