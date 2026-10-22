import { Button, Logo, Tooltip } from "@xsocial/ui";
import { RefreshCw } from "lucide-react";
import { useState } from "react";

import { type AccountStanding, api, attempt, type Status } from "@/api";
import { OrgSwitcher } from "@/components/org/switcher";
import type { Loaded } from "@/hooks/command";

export const TABS = [
	"activity",
	"schedules",
	"leads",
	"refs",
	"runs",
	"analytics",
	"settings",
] as const;
export type Tab = (typeof TABS)[number];

const TAB_LABELS: Record<Tab, string> = {
	activity: "Activity",
	schedules: "Schedules",
	leads: "Leads",
	refs: "Refs",
	runs: "Runs",
	analytics: "Analytics",
	settings: "Settings",
};

// The nav bar: the wordmark, the screens with their counts, and at its end the org this device
// works in and an update waiting to install. Where the monitor stands, and Run now, are on the
// Runs screen.
export function Header({
	tab,
	onTab,
	status,
	account,
}: {
	tab: Tab;
	onTab: (tab: Tab) => void;
	status: Loaded<Status>;
	account: AccountStanding;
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
			<div className="ms-auto flex items-center gap-2">
				<OrgSwitcher account={account} onSettings={() => onTab("settings")} />
				<UpdateNow status={status} />
			</div>
		</header>
	);
}

// "↻ Update to 1.7.0" at the end of the bar while a newer version is downloaded and waiting:
// it installs itself when Xsocial is idle (src-tauri/src/updates.rs), and this restarts into it
// now. "Updating…" while it installs. Nothing otherwise.
function UpdateNow({ status }: { status: Loaded<Status> }) {
	const [asked, setAsked] = useState(false);
	if (status.state !== "ready") return null;
	const { update } = status.data;
	if (update.state !== "ready" && update.state !== "installing") return null;
	const installing = asked || update.state === "installing";
	async function install() {
		setAsked(true);
		await attempt(api.installUpdate);
		setAsked(false);
	}
	return (
		<Tooltip
			label={`Xsocial ${update.version} is ready`}
			hint="Restarts Xsocial into it now. Otherwise it updates itself the next time you are not using it."
		>
			<Button
				variant="primary"
				disabled={installing}
				onClick={install}
				className="ms-auto flex items-center gap-1.5"
			>
				<RefreshCw aria-hidden="true" className="size-4" />
				<UpdateLabel installing={installing} version={update.version} />
			</Button>
		</Tooltip>
	);
}

function UpdateLabel({ installing, version }: { installing: boolean; version: string }) {
	if (installing) return "Updating…";
	return `Update to ${version}`;
}

// A tab's number, and what it counts, for screen readers: "3 new". `calls` marks a number that
// asks for the user's attention when it is above zero.
type TabCount = { value: number; means: string; calls: boolean };

// The number a tab shows: on Activity, the activities waiting for the user's review; on
// Schedules, what failed, which asks for them, or else what waits in the queue, which does not;
// on Leads, how many are monitored. None on Refs, Runs and Settings, or while the status loads.
//
// | tab       | app status                                  | count                  |
// | --------- | ------------------------------------------- | ---------------------- |
// | Activity  | `{ toReview: { total: 4, … } }`             | 4, to review (blue)    |
// | Schedules | `{ queued: 3, failed: 1 }`                  | 1, failed (blue)       |
// | Schedules | `{ queued: 3, failed: 0 }`                  | 3, queued (grey)       |
function tabCount(tab: Tab, status: Loaded<Status>): TabCount | null {
	if (status.state !== "ready") return null;
	const { toReview, queued, failed, leads } = status.data;
	if (tab === "activity") return { value: toReview.total, means: "to review", calls: true };
	if (tab === "schedules" && failed > 0) return { value: failed, means: "failed", calls: true };
	if (tab === "schedules") return { value: queued, means: "queued", calls: false };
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
		count.calls && count.value > 0 ? "bg-link text-white" : "bg-hairline-soft text-mute";
	return (
		<span className={`min-w-5 rounded-full px-1.5 text-center text-eyebrow ${colors}`}>
			{shown}
			<span className="sr-only"> {count.means}</span>
		</span>
	);
}
