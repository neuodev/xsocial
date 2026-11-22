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
	Building,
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
	HeartPulse,
	History,
	Images,
	Inbox,
	KeyRound,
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

import { type AccountStanding, api, type Status, toastFailure } from "@/api";
import { ProfilesMeter } from "@/components/meter";
import {
	type ActivityView,
	type ContentPage,
	isPaged,
	isRoot,
	type LeadsPage,
	type Pages,
	pagesOf,
	type ScheduleView,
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

/** Each screen's icon but Agent's, which is the agent's own mark (`TabIcon`). */
const ICON_BY_TAB: Record<Exclude<Tab, "agent">, LucideIcon> = {
	leads: Users,
	content: SquarePen,
	work: ListChecks,
	settings: Settings,
};

/**
 * The window's sidebar, Linear-style, flat on the canvas beside the screen's panel (frame.tsx):
 * the wordmark, the screens with their counts, and at its foot an update waiting to install,
 * and the org this device works in. The modules (Leads, Content, Work) always show their pages
 * under them, hanging from a guide line, each with its icon and count; Settings, while open. The
 * row of the page open is the one highlighted: a module's own when its row's page is open
 * (Leads' list), else the page's. Where the monitor stands, and Run now, are on Leads › Runs.
 *
 *   ✕ Xsocial
 *   ▢ Agent
 *   ▢ Leads          12       ← its row opens the leads' list
 *   │ ▢ Activities    3       ← highlighted: open
 *   │ ▢ Schedules     1
 *   │ ▢ Runs
 *   │ ▢ Analytics
 *   ▢ Content
 *   │ ▢ Ideas
 *   │ …
 *   ▢ Work
 *   │ ▢ My issues
 *   │ …
 *   ▢ Settings
 *
 *   ◔ 134 / 200 profiles today      ← the LinkedIn account's views (meter.tsx)
 *   (↻ Update to 1.7.0)
 *   (Acme ▾)
 *
 * A screen opens on its first page (Leads on its list, Content on Ideas); a page, the page.
 *
 * Collapsed (the button at its top, or ⌘B: remembered across launches), it is a rail of icons,
 * Linear-style, freeing the room for the screen: 56px wide (its 12px sides around the 32px
 * column of icons), each icon's name in a tooltip beside it, a count asking for the user a blue
 * dot on its icon. A screen's pages stay in the same flat column, on a soft grey block, so they
 * read as its. It narrows and widens in 200ms, its names fading as it goes (none with reduced
 * motion).
 *
 *   [⇥]
 *   [▢]
 *   [▢]           ← Leads
 *   ┌──┐
 *   │▣•│          ← its pages, on the block; Activities open, the dot: activities to review
 *   │▢ │
 *   └──┘
 *   [▢]
 */
export function Sidebar({
	screen,
	pages,
	onGo,
	status,
	account,
}: {
	/** The screen picked. */
	screen: Tab;
	/** The page open in each screen made of pages. */
	pages: Pages;
	/** Opens a screen, on a page or its first. */
	onGo: (screen: Tab, page: string | null) => void;
	/** Where the monitor stands, for the rows' counts. */
	status: Loaded<Status>;
	/** Who is signed in on this device, for the org at its foot. */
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
					<ProfilesMeter
						status={status}
						collapsed={collapsed}
						onOpen={() => onGo("settings", "linkedin")}
					/>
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
		<div className="flex h-11 shrink-0 items-center justify-between">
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

/**
 * A page's icon: a lucide icon, or a brand's mark drawn as one (`GithubIcon`), each hidden from
 * screen readers itself, its row's name saying what it is.
 */
type PageGlyph = ComponentType<{ className?: string }>;

/**
 * The icon of each page, beside its name under its screen, and of each view, beside its name in
 * the spotlight; a module's own page (Leads' list) has its module's.
 */
const ICON_BY_PAGE: Record<
	Exclude<LeadsPage, "leads"> | ActivityView | ScheduleView | ContentPage | WorkPage | SettingsPage,
	PageGlyph
> = {
	companies: Building,
	activities: Inbox,
	schedules: CalendarClock,
	runs: History,
	analytics: ChartNoAxesColumn,
	review: ListTodo,
	writing: PenLine,
	feed: Rss,
	queue: ListOrdered,
	published: CircleCheck,
	failed: CircleAlert,
	insights: TrendingUp,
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
	linkedin: HeartPulse,
	publishing: Send,
	publora: KeyRound,
	ai: Sparkles,
	skills: GraduationCap,
	github: GithubIcon,
	app: AppWindow,
};

// A screen's row, and its pages under it: a module's always (`UNFOLDED`), Settings' while open.
// One row is highlighted, the open page's, Linear-style: the screen's own when it is one page
// (Agent) or its own page is open (Leads' list), else its page's under it.
//
//   ▢ Leads          12
//   │ ▣ Activities    3   ← highlighted: Leads › Activities open
//   │ ▢ Schedules
//
//   ▣ Leads          12   ← highlighted: the leads' list open
//   │ ▢ Activities    3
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
	// The page open in it, when it is open and made of pages.
	const page = active && isPaged(tab) ? pages[tab] : null;
	// Its row is the one highlighted while its own page shows: Agent, Leads' list.
	const own = active && (page === null || isRoot(tab, page));
	// Its pages show while it is open, and always for a module (`UNFOLDED`).
	const listed = active || UNFOLDED.includes(tab) ? pagesOf(tab) : [];
	return (
		<>
			<TabLink tab={tab} active={own} count={tabCount(tab, status)} onTab={() => onGo(tab, null)} />
			<PageList listed={listed.length}>
				{listed.map((each) => (
					<PageLink
						key={each.page}
						page={each.page}
						label={each.label}
						active={page === each.page}
						count={pageCount(tab, each.page, status)}
						onOpen={() => onGo(tab, each.page)}
					/>
				))}
			</PageList>
		</>
	);
}

// The modules, whose pages always show under them, open or not.
const UNFOLDED: Tab[] = ["leads", "content", "work"];

// A screen's pages, hanging from a hairline guide under its icon; collapsed, in the same flat
// column of icons as the screens, on a soft grey block, so they read as the screen's above them.
// Nothing for a screen without pages, or one not open nor unfolded.
function PageList({ listed, children }: { listed: number; children: ReactNode }) {
	const collapsed = useContext(Collapsed);
	if (listed === 0) return null;
	const hung = collapsed ? "rounded-md bg-hairline-soft" : "ms-4 border-hairline border-s ps-1.5";
	return <div className={`my-0.5 flex flex-col gap-px ${hung}`}>{children}</div>;
}

// One page's row under its screen's, DESIGN.md's sidebar item (§7: 28px, rounded 8px, its label
// 13/500), in the body grey: its icon and name, the open one highlighted as a screen's row is, a
// grey step darker than a hovered one. Collapsed, on its
// block: its icon, filling a step darker than the block on hover, and the open one filled so.
//
// | collapsed | open | looks                                  |
// | --------- | ---- | -------------------------------------- |
// | no        | no   | body grey; soft fill, ink on hover     |
// | no        | yes  | ink on the hairline fill               |
// | yes       | no   | body grey; darker fill, ink on hover   |
// | yes       | yes  | ink on the darker fill                 |
function pageLinkOf(collapsed: boolean, active: boolean): string {
	const color = active ? "bg-hairline text-ink" : "text-body hover:text-ink";
	const fill = collapsed ? "hover:bg-hairline" : "hover:bg-hairline-soft";
	return `relative flex h-7 cursor-pointer items-center gap-2 rounded-card px-2 text-label-sm transition-colors ${color} ${fill}`;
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
				<PageIcon page={page} />
				<RowLabel label={label} />
				<Count count={count} />
			</button>
		</RailTip>
	);
}

// A page's icon, 14px (DESIGN.md's 16px, a size down as lucide's glyphs fill more of their box),
// as its row shows it; the spotlight's too (spotlight/spotlight.tsx).
export function PageIcon({ page }: { page: string }) {
	const Icon = pageIconOf(page);
	if (Icon === null) return null;
	return <Icon className="size-3.5 shrink-0" />;
}

/**
 * The icon of the page `page`; none for a page the sidebar has no icon for.
 *
 *   "refs" → Bookmark; "leads" (a module's own page) → none
 */
function pageIconOf(page: string): PageGlyph | null {
	const iconEntry = Object.entries(ICON_BY_PAGE).find(([name]) => name === page);
	if (iconEntry === undefined) return null;
	const [, icon] = iconEntry;
	return icon;
}

// The number a page shows: on Activities, the activities waiting for the user's review; on
// Schedules, what failed, which asks for them, or else what waits in the queue, which does not;
// none for the other pages, or while the status loads.
//
// | page               | app status                      | count               |
// | ------------------ | ------------------------------- | ------------------- |
// | Leads › Activities | `{ toReview: { total: 4, … } }` | 4, to review (blue) |
// | Leads › Schedules  | `{ queued: 3, failed: 1 }`      | 1, failed (blue)    |
// | Leads › Schedules  | `{ queued: 3, failed: 0 }`      | 3, queued (grey)    |
// | Leads › Runs       | any                             | none                |
function pageCount(tab: Tab, page: string, status: Loaded<Status>): TabCount | null {
	if (status.state !== "ready" || tab !== "leads") return null;
	const { toReview, queued, failed } = status.data;
	if (page === "activities") return { value: toReview.total, means: "to review", calls: true };
	if (page === "schedules" && failed > 0) return { value: failed, means: "failed", calls: true };
	if (page === "schedules") return { value: queued, means: "queued", calls: false };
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
		await toastFailure(api.installUpdate());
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

// The number a screen's row shows: on Leads, its list's, how many leads are monitored. None on
// Agent, Content, Work and Settings, or while the status loads.
//
// | tab   | app status      | count             |
// | ----- | --------------- | ----------------- |
// | Leads | `{ leads: 12 }` | 12, monitored     |
// | Work  | any             | none              |
function tabCount(tab: Tab, status: Loaded<Status>): TabCount | null {
	if (status.state !== "ready" || tab !== "leads") return null;
	return { value: status.data.leads, means: "monitored", calls: false };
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
				className={`relative flex h-7 cursor-pointer items-center gap-2 rounded-card px-2 text-label-sm transition-colors ${color}`}
				onClick={() => onTab(tab)}
			>
				<TabIcon tab={tab} />
				<RowLabel label={label} />
				<Count count={count} />
			</button>
		</RailTip>
	);
}

// A screen's icon, 14px as a page's: Agent's the agent's own mark (@xsocial/ui), the same pointer
// as on its button; the others lucide's.
export function TabIcon({ tab }: { tab: Tab }) {
	if (tab === "agent") return <AgentIcon className="size-3.5" />;
	const Icon = ICON_BY_TAB[tab];
	return <Icon aria-hidden="true" className="size-3.5 shrink-0" />;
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

// The collapsed row's dot: 6px of the accent blue at its icon's top right (the 14px icon spans
// 8px to 22px of the 28px row, 7px to 21px down; the dot sits at 18px to 24px, 4px from the
// top); none for a count not asking for the user, or at zero.
function CallingDot({ count }: { count: TabCount }) {
	if (!count.calls || count.value === 0) return null;
	return (
		<span className="absolute start-4.5 top-1 size-1.5 rounded-full bg-link">
			<span className="sr-only">
				{count.value} {count.means}
			</span>
		</span>
	);
}
