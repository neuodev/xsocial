import { Button, Logo, Tooltip } from "@xsocial/ui";
import {
	CalendarClock,
	ChartNoAxesColumn,
	History,
	Inbox,
	type LucideIcon,
	RefreshCw,
	Settings,
	SquarePen,
	Users,
} from "lucide-react";
import { useState } from "react";

import { type AccountStanding, api, attempt, type Status } from "@/api";
import { OrgSwitcher } from "@/components/org/switcher";
import type { Loaded } from "@/hooks/command";

export const TABS = [
	"activity",
	"schedules",
	"leads",
	"content",
	"runs",
	"analytics",
	"settings",
] as const;
export type Tab = (typeof TABS)[number];

// The screens listed at the sidebar's top, in order; Settings sits apart, at its foot.
const SCREENS = TABS.filter((tab) => tab !== "settings");

export const TAB_LABELS: Record<Tab, string> = {
	activity: "Activity",
	schedules: "Schedules",
	leads: "Leads",
	content: "Content",
	runs: "Runs",
	analytics: "Analytics",
	settings: "Settings",
};

const TAB_ICONS: Record<Tab, LucideIcon> = {
	activity: Inbox,
	schedules: CalendarClock,
	leads: Users,
	content: SquarePen,
	runs: History,
	analytics: ChartNoAxesColumn,
	settings: Settings,
};

// The window's sidebar, Linear-style, flat on the canvas beside the screen's panel (frame.tsx):
// the wordmark, the screens with their counts, and at its foot Settings, an update waiting to
// install, and the org this device works in. Where the monitor stands, and Run now, are on the
// Runs screen.
//
//   ✕ Xsocial
//   ▢ Activity        3
//   ▢ Schedules       1
//   ▢ Leads          12
//   ▢ Content
//   ▢ Runs
//   ▢ Analytics
//
//   ▢ Settings
//   (↻ Update to 1.7.0)
//   (Acme ▾)
export function Sidebar({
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
		<aside className="flex w-56 shrink-0 flex-col gap-4 px-3 pt-2 pb-3">
			<div className="flex h-12 items-center px-2">
				<Logo />
			</div>
			<nav aria-label="Screens" className="flex flex-col gap-px">
				{SCREENS.map((item) => (
					<TabLink
						key={item}
						tab={item}
						active={item === tab}
						count={tabCount(item, status)}
						onTab={onTab}
					/>
				))}
			</nav>
			<div className="mt-auto flex flex-col gap-2">
				<TabLink tab="settings" active={tab === "settings"} count={null} onTab={onTab} />
				<UpdateNow status={status} />
				<OrgSwitcher account={account} />
			</div>
		</aside>
	);
}

// "↻ Update to 1.7.0" at the sidebar's foot while a newer version is downloaded and waiting: it
// installs itself when Xsocial is idle (src-tauri/src/updates.rs), and this restarts into it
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
				className="flex items-center justify-center gap-1.5"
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
// on Leads, how many are monitored. None on Content, Runs, Analytics and Settings, or while the
// status loads.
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

// One screen's row: its icon, its name, and its count at the end.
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
	const Icon = TAB_ICONS[tab];
	return (
		<button
			type="button"
			aria-current={current}
			className={`flex h-8 cursor-pointer items-center gap-2 rounded-sm px-2 text-label-sm transition-colors ${color}`}
			onClick={() => onTab(tab)}
		>
			<Icon aria-hidden="true" className="size-4 shrink-0" />
			<span className="min-w-0 flex-1 truncate text-start">{TAB_LABELS[tab]}</span>
			<Count count={count} />
		</button>
	);
}

// "12", or "99+" past 99, read to screen readers as "12 new". On the accent blue DESIGN.md keeps
// for what is active when it calls for the user (something new, something to review); otherwise
// plain, in the muted grey, as a total or a zero, Linear-style.
//
// | tab       | value | looks |
// | --------- | ----- | ----- |
// | Activity  | 3     | blue  |
// | Activity  | 0     | grey  |
// | Leads     | 12    | grey  |
function Count({ count }: { count: TabCount | null }) {
	if (count === null) return null;
	const shown = count.value > 99 ? "99+" : String(count.value);
	const colors = count.calls && count.value > 0 ? "bg-link text-white" : "text-mute";
	return (
		<span className={`min-w-5 rounded-full px-1.5 text-center text-eyebrow ${colors}`}>
			{shown}
			<span className="sr-only"> {count.means}</span>
		</span>
	);
}
