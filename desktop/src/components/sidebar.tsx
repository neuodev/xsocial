import {
	AgentIcon,
	Button,
	GithubIcon,
	IconButton,
	isMac,
	isShortcut,
	keysOf,
	Logo,
	Tooltip,
	useLatest,
} from "@xsocial/ui";
import {
	AppWindow,
	Bookmark,
	Box,
	Building2,
	CalendarClock,
	ChartNoAxesColumn,
	CircleAlert,
	CircleCheck,
	CircleDashed,
	CircleDot,
	CircleUserRound,
	Clock,
	Compass,
	FilePen,
	GraduationCap,
	History,
	Images,
	Inbox,
	Layers,
	Lightbulb,
	ListChecks,
	ListOrdered,
	ListTodo,
	type LucideIcon,
	PanelLeftClose,
	PanelLeftOpen,
	PenLine,
	Radar,
	RadioTower,
	RefreshCw,
	Rss,
	Send,
	Settings,
	Sparkles,
	SquarePen,
	TrendingUp,
	UserRound,
	Users,
} from "lucide-react";
import {
	type ComponentType,
	createContext,
	type ReactElement,
	type ReactNode,
	useContext,
	useEffect,
	useState,
} from "react";
import { z } from "zod";

import { type AccountStanding, api, attempt, type Status } from "@/api";
import {
	type ActivityPage,
	type ContentPage,
	isPaged,
	type Pages,
	pagesOf,
	type SchedulePage,
	type SettingsPage,
	TAB_LABELS,
	TABS,
	type Tab,
	type WorkPage,
} from "@/components/navigation";
import { OrgSwitcher } from "@/components/org/switcher";
import type { Loaded } from "@/hooks/command";
import { useRemembered } from "@/hooks/remembered";

export { TAB_LABELS, TABS, type Tab };

// The screens listed at the sidebar's top, in order, Settings last among them.
const SCREENS = TABS;

// Each screen's icon but Agent's, which is the agent's own mark (`TabIcon`).
const TAB_ICONS: Record<Exclude<Tab, "agent">, LucideIcon> = {
	activity: Inbox,
	schedules: CalendarClock,
	leads: Users,
	content: SquarePen,
	work: ListChecks,
	runs: History,
	analytics: ChartNoAxesColumn,
	settings: Settings,
};

// The window's sidebar, Linear-style, flat on the canvas beside the screen's panel (frame.tsx):
// the wordmark, the screens with their counts, and at its foot Settings, an update waiting to
// install, and the org this device works in. The open screen is the one row highlighted; one
// made of pages (navigation.ts) shows them under it while it is open, hanging from a guide line,
// each with its icon and count (the screen's own count moving to them), the open page in ink.
// Where the monitor stands, and Run now, are on the Runs screen.
//
//   ✕ Xsocial
//   ▢ Agent
//   ▣ Activity                ← highlighted
//   │ ☑ To review     3       ← ink
//   │ ✎ Writing       1
//   │ ⌁ Feed
//   ▢ Schedules       1
//   ▢ Leads          12
//   ▢ Content
//   ▢ Work
//   ▢ Runs
//   ▢ Analytics
//   ▢ Settings
//
//   (↻ Update to 1.7.0)
//   (Acme ▾)
//
// A screen opens on its first page (Activity on To review); a page, the page.
//
// Collapsed (the button at its top, or ⌘B: remembered across launches), it is a rail of icons, Linear-
// style, freeing the room for the screen: 56px wide (its 12px sides around the 32px column of
// icons), each icon's name in a tooltip beside it, a count asking for the user a blue dot on its
// icon. A screen's pages stay in the same flat column, on a soft grey block, so they read as its.
// It narrows and widens in 200ms, its names fading as it goes (none with reduced motion).
//
//   [⇥]
//   [▢]
//   [▣]•          ← Activity, open; the dot: activities to review
//   ┌──┐
//   │☑ │          ← its pages, on the block
//   │✎ │
//   └──┘
//   [▢]
export function Sidebar({
	screen,
	pages,
	onGo,
	status,
	account,
}: {
	screen: Tab;
	pages: Pages;
	onGo: (screen: Tab, page: string | null) => void;
	status: Loaded<Status>;
	account: AccountStanding;
}) {
	const [collapsed, setCollapsed] = useRemembered("sidebar-collapsed", z.boolean(), false);
	useShortcut(() => setCollapsed(!collapsed));
	return (
		<Collapsed.Provider value={collapsed}>
			<aside className={railOf(collapsed)}>
				<Header collapsed={collapsed} onToggle={() => setCollapsed(!collapsed)} />
				<nav aria-label="Screens" className="flex flex-col gap-px">
					{SCREENS.map((item) => (
						<Screen key={item} tab={item} open={screen} pages={pages} status={status} onGo={onGo} />
					))}
				</nav>
				<div className="mt-auto flex flex-col gap-2">
					<UpdateNow status={status} />
					<div className="overflow-hidden">
						<OrgSwitcher account={account} />
					</div>
				</div>
			</aside>
		</Collapsed.Provider>
	);
}

// Whether the sidebar is collapsed to its icons, for its rows to read.
const Collapsed = createContext(false);

const MAC = isMac(navigator.userAgent);

// Calls `onPress` on ⌘B (Ctrl+B off a Mac) wherever the focus is, Linear's and Zed's toggle of
// the sidebar, and keeps the browser from doing its own with it; but not in a rich text field (a
// comment, a draft), where ⌘B is bold. Listened for once; the latest `onPress` is the one called.
function useShortcut(onPress: () => void) {
	const latest = useLatest(onPress);
	useEffect(() => {
		function keys(event: KeyboardEvent) {
			if (!isShortcut(event, MAC, "b") || inRichText(event.target)) return;
			event.preventDefault();
			latest.current();
		}
		window.addEventListener("keydown", keys);
		return () => window.removeEventListener("keydown", keys);
	}, [latest]);
}

// Whether a key goes to a rich text field (contenteditable), where ⌘B makes the text bold.
function inRichText(target: EventTarget | null): boolean {
	return target instanceof HTMLElement && target.isContentEditable;
}

// The sidebar's column: 224px wide, or 56px collapsed, its width moving between the two. What
// overflows it while it is narrow (a name on its way out) is cut off, never scrolled to.
function railOf(collapsed: boolean): string {
	const width = collapsed ? "w-14" : "w-56";
	return `flex shrink-0 flex-col gap-4 overflow-y-auto overflow-x-hidden px-3 pt-2 pb-3 transition-[width] duration-200 ease-out motion-reduce:transition-none ${width}`;
}

// The sidebar's top: the wordmark, and at its end the button collapsing it; collapsed, the
// button alone, in the column of icons, to expand it again.
//
//   ✕ Xsocial        [⇤]
//   [⇥]                     collapsed
function Header({ collapsed, onToggle }: { collapsed: boolean; onToggle: () => void }) {
	const toggle = toggleOf(collapsed);
	return (
		<div className="flex h-12 shrink-0 items-center justify-between">
			<Wordmark collapsed={collapsed} />
			<IconButton
				label={toggle.label}
				icon={<toggle.Icon aria-hidden="true" />}
				keys={keysOf(MAC, "b")}
				onClick={onToggle}
			/>
		</div>
	);
}

function Wordmark({ collapsed }: { collapsed: boolean }) {
	if (collapsed) return null;
	return (
		<span className="px-2">
			<Logo />
		</span>
	);
}

// What the button at the top does, as it stands.
//
//   expanded  → "Collapse the sidebar", ⇤
//   collapsed → "Expand the sidebar", ⇥
function toggleOf(collapsed: boolean): { label: string; Icon: LucideIcon } {
	if (collapsed) return { label: "Expand the sidebar", Icon: PanelLeftOpen };
	return { label: "Collapse the sidebar", Icon: PanelLeftClose };
}

// A row's name in a tooltip beside it while the sidebar is collapsed, its count with it
// ("To review · 3"); the row alone while it is not, its name showing in it.
function RailTip({
	label,
	count,
	children,
}: {
	label: string;
	count: TabCount | null;
	children: ReactElement;
}) {
	if (!useContext(Collapsed)) return children;
	return (
		<Tooltip label={tipOf(label, count)} side="right">
			{children}
		</Tooltip>
	);
}

// A row's tooltip: its name, and its count when it has one above zero.
//
//   "To review", 3 → "To review · 3"; "Leads", 0 → "Leads"; "Agent", none → "Agent"
function tipOf(label: string, count: TabCount | null): string {
	if (count === null || count.value === 0) return label;
	return `${label} · ${count.value}`;
}

// A row's name, fading out as the sidebar collapses and in as it expands.
function RowLabel({ label }: { label: string }) {
	const shown = useContext(Collapsed) ? "opacity-0" : "opacity-100";
	return (
		<span
			className={`min-w-0 flex-1 truncate text-start transition-opacity duration-200 motion-reduce:transition-none ${shown}`}
		>
			{label}
		</span>
	);
}

// A page's icon: a lucide icon, or a brand's mark drawn as one (`GithubIcon`), each hidden from
// screen readers itself, its row's name saying what it is.
type PageGlyph = ComponentType<{ className?: string }>;

// The icon of each page, beside its name under its screen.
const PAGE_ICONS: Record<
	ActivityPage | SchedulePage | ContentPage | WorkPage | SettingsPage,
	PageGlyph
> = {
	review: ListTodo,
	writing: PenLine,
	feed: Rss,
	queue: ListOrdered,
	published: CircleCheck,
	insights: TrendingUp,
	failed: CircleAlert,
	ideas: Lightbulb,
	drafts: FilePen,
	scheduled: Clock,
	refs: Bookmark,
	assets: Images,
	channels: RadioTower,
	strategy: Compass,
	mine: CircleUserRound,
	active: CircleDot,
	backlog: CircleDashed,
	all: Layers,
	projects: Box,
	account: UserRound,
	org: Building2,
	collection: Radar,
	publishing: Send,
	ai: Sparkles,
	skills: GraduationCap,
	github: GithubIcon,
	app: AppWindow,
};

// A screen's row, and while it is open, its pages under it; Content's always, unfolded
// (`UNFOLDED`). The open screen is the one row highlighted; its pages hang under it from a guide
// line, the open one in ink with its stretch of the line drawn in ink too, never a second
// highlighted row. Under a screen not open, no page is in ink.
//
//   ▣ Content            ← highlighted
//   │ 💡 Ideas            ← ink, the line beside it ink
//   │ 🔖 Refs
//   │ 📡 Channels
//
//   ▣ Leads              ← highlighted
//   ▢ Content
//   │ 💡 Ideas            ← grey, as every page here
//   │ 🔖 Refs
function Screen({
	tab,
	open,
	pages,
	status,
	onGo,
}: {
	tab: Tab;
	open: Tab;
	pages: Pages;
	status: Loaded<Status>;
	onGo: (screen: Tab, page: string | null) => void;
}) {
	const active = tab === open;
	// Its pages show while it is open, and always for a screen kept unfolded (Content).
	const listed = active || UNFOLDED.includes(tab) ? pagesOf(tab) : [];
	// The screen's own count moves down to its pages while they show (Activity's to review, onto
	// To review).
	const count = listed.length > 0 ? null : tabCount(tab, status);
	return (
		<>
			<TabLink tab={tab} active={active} count={count} onTab={() => onGo(tab, null)} />
			<PageList listed={listed.length}>
				{listed.map((each) => (
					<PageLink
						key={each.page}
						page={each.page}
						label={each.label}
						active={active && isPaged(tab) && pages[tab] === each.page}
						count={pageCount(tab, each.page, status)}
						onOpen={() => onGo(tab, each.page)}
					/>
				))}
			</PageList>
		</>
	);
}

// The screens whose pages always show under them, open or not.
const UNFOLDED: Tab[] = ["content"];

// A screen's pages, hanging from a hairline guide under its icon; collapsed, in the same flat
// column of icons as the screens, on a soft grey block, so they read as the screen's above them.
// Nothing for a screen without pages, or one not open nor unfolded.
function PageList({ listed, children }: { listed: number; children: ReactNode }) {
	const collapsed = useContext(Collapsed);
	if (listed === 0) return null;
	const hung = collapsed ? "rounded-md bg-hairline-soft" : "ms-4 border-hairline border-s ps-1.5";
	return <div className={`my-0.5 flex flex-col gap-px ${hung}`}>{children}</div>;
}

// One page's row under its screen's, in the body grey: its icon and name, the open one in ink,
// its stretch of the guide line in ink beside it. Collapsed, on its block: its icon, filling a
// step darker than the block on hover, and the open one filled so, in ink.
//
// | collapsed | open | looks                                  |
// | --------- | ---- | -------------------------------------- |
// | no        | no   | body grey; soft fill, ink on hover     |
// | no        | yes  | ink                                    |
// | yes       | no   | body grey; darker fill, ink on hover   |
// | yes       | yes  | ink on the darker fill                 |
function pageLinkOf(collapsed: boolean, active: boolean): string {
	const color = active ? "text-ink" : "text-body hover:text-ink";
	const fill = collapsed ? "hover:bg-hairline" : "hover:bg-hairline-soft";
	const open = collapsed && active ? "bg-hairline" : "";
	return `relative flex h-7 cursor-pointer items-center gap-2 rounded-sm px-2 text-label-sm transition-colors ${color} ${fill} ${open}`;
}

function PageLink({
	page,
	label,
	active,
	count,
	onOpen,
}: {
	page: string;
	label: string;
	active: boolean;
	count: TabCount | null;
	onOpen: () => void;
}) {
	const collapsed = useContext(Collapsed);
	const current = active ? "page" : undefined;
	return (
		<RailTip label={label} count={count}>
			<button
				type="button"
				aria-current={current}
				aria-label={label}
				className={pageLinkOf(collapsed, active)}
				onClick={onOpen}
			>
				<OpenMark active={active} />
				<PageIcon page={page} />
				<RowLabel label={label} />
				<Count count={count} />
			</button>
		</RailTip>
	);
}

// The open page's stretch of the guide line, drawn over it in ink: 1px wide, as tall as the row
// but its rounding, 7px to the left of the row (its 6px gap and the line's own 1px). None while
// collapsed, with no guide line.
function OpenMark({ active }: { active: boolean }) {
	const collapsed = useContext(Collapsed);
	if (!active || collapsed) return null;
	return <span aria-hidden="true" className="absolute inset-y-1 -start-[7px] w-px bg-ink" />;
}

// A page's icon, 16px, as its row shows it; the spotlight's too (spotlight/spotlight.tsx).
export function PageIcon({ page }: { page: string }) {
	const Icon = pageIconOf(page);
	if (Icon === null) return null;
	return <Icon className="size-4 shrink-0" />;
}

// The icon of the page `page`; none for a page the sidebar has no icon for.
//   "refs" → Bookmark; "drafts" (no such page) → none
function pageIconOf(page: string): PageGlyph | null {
	const found = Object.entries(PAGE_ICONS).find(([name]) => name === page);
	if (found === undefined) return null;
	return found[1];
}

// The number a page shows: To review's activities waiting, Writing's suggestions on their way
// (or failed), the Queue's schedules waiting, and what Failed, which asks for the user; none for
// the other pages, or while the status loads.
//
// | page                 | app status                         | count               |
// | -------------------- | ---------------------------------- | ------------------- |
// | Activity › To review | `{ toReview: { total: 4, … } }`    | 4, to review (blue) |
// | Activity › Writing   | `{ writing: 1, failedWriting: 2 }` | 3, being written    |
// | Schedules › Failed   | `{ failed: 1 }`                    | 1, failed (blue)    |
// | Schedules › Failed   | `{ failed: 0 }`                    | none                |
function pageCount(tab: Tab, page: string, status: Loaded<Status>): TabCount | null {
	if (status.state !== "ready") return null;
	const { toReview, writing, failedWriting, queued, failed } = status.data;
	if (tab === "activity" && page === "review") {
		return { value: toReview.total, means: "to review", calls: true };
	}
	if (tab === "activity" && page === "writing") {
		return { value: writing + failedWriting, means: "being written", calls: false };
	}
	if (tab === "schedules" && page === "queue") {
		return { value: queued, means: "queued", calls: false };
	}
	if (tab === "schedules" && page === "failed" && failed > 0) {
		return { value: failed, means: "failed", calls: true };
	}
	return null;
}

// "↻ Update to 1.7.0" at the sidebar's foot while a newer version is downloaded and waiting: it
// installs itself when Xsocial is idle (src-tauri/src/updates.rs), and this restarts into it
// now. "Updating…" while it installs. Nothing otherwise.
function UpdateNow({ status }: { status: Loaded<Status> }) {
	const collapsed = useContext(Collapsed);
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
	// Collapsed, its icon alone, ringed in the accent blue, its label in its tooltip.
	if (collapsed) {
		return (
			<IconButton
				label={`Update to ${update.version}`}
				hint="Restarts Xsocial into it now."
				tone="accent"
				disabled={installing}
				icon={<RefreshCw aria-hidden="true" />}
				onClick={install}
			/>
		);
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
// on Leads, how many are monitored. None on Agent, Content, Runs, Analytics and Settings, or while
// the status loads.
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
	const label = TAB_LABELS[tab];
	return (
		<RailTip label={label} count={count}>
			<button
				type="button"
				aria-current={current}
				aria-label={label}
				className={`relative flex h-8 cursor-pointer items-center gap-2 rounded-sm px-2 text-label-sm transition-colors ${color}`}
				onClick={() => onTab(tab)}
			>
				<TabIcon tab={tab} />
				<RowLabel label={label} />
				<Count count={count} />
			</button>
		</RailTip>
	);
}

// A screen's icon, 16px: Agent's the agent's own mark (@xsocial/ui), the same pointer as on its
// button, the others lucide's.
export function TabIcon({ tab }: { tab: Tab }) {
	if (tab === "agent") return <AgentIcon className="size-4" />;
	const Icon = TAB_ICONS[tab];
	return <Icon aria-hidden="true" className="size-4 shrink-0" />;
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
//
// Collapsed, with no room for it, a count asking for the user is a blue dot on the row's icon's
// top right; any other, nothing (both said in the row's tooltip).
function Count({ count }: { count: TabCount | null }) {
	const collapsed = useContext(Collapsed);
	if (count === null) return null;
	if (collapsed) return <CallingDot count={count} />;
	const shown = count.value > 99 ? "99+" : String(count.value);
	const colors = count.calls && count.value > 0 ? "bg-link text-white" : "text-mute";
	return (
		<span className={`min-w-5 rounded-full px-1.5 text-center text-eyebrow ${colors}`}>
			{shown}
			<span className="sr-only"> {count.means}</span>
		</span>
	);
}

// The collapsed row's dot: 6px of the accent blue at its icon's top right (the icon spans 8px to
// 24px of the row; the dot sits at 20px to 26px, 6px from the top); none for a count not asking
// for the user, or at zero.
function CallingDot({ count }: { count: TabCount }) {
	if (!count.calls || count.value === 0) return null;
	return (
		<span className="absolute start-5 top-1.5 size-1.5 rounded-full bg-link">
			<span className="sr-only">
				{count.value} {count.means}
			</span>
		</span>
	);
}
