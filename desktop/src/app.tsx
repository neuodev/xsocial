import type { OrgId } from "@xsocial/common";
import {
	AgentContext,
	AgentPanel,
	type AgentView,
	type Ask,
	type Quote,
	Quoting,
	sendQuote,
	Toasts,
	useAsk,
} from "@xsocial/ui";
import { useCallback, useState } from "react";

import { type AccountStanding, api, type Status } from "@/api";
import { ACCOUNT_TOPICS, type Topic } from "@/changes";
import { BackUpFirst } from "@/components/account/backup";
import { CouldNotOpen, Opening, OrgFirst, SignInFirst } from "@/components/account/door";
import { AgentScreen } from "@/components/agent/screen";
import { SOURCE } from "@/components/agent/source";
import { Analytics } from "@/components/analytics/analytics";
import { Companies } from "@/components/companies/companies";
import { Content } from "@/components/content/content";
import { Activity } from "@/components/feed/feed";
import { Frame } from "@/components/frame";
import { Work } from "@/components/issues/issues";
import { Leads } from "@/components/leads/leads";
import {
	FIRST_PAGES,
	FIRST_VIEWS,
	isPaged,
	isViewed,
	type LeadsPage,
	opening,
	type Pages,
	PagesSchema,
	ScreenSchema,
	type Tab,
	trailOf,
	type Viewed,
	type Views,
	ViewsSchema,
	viewing,
} from "@/components/navigation";
import { DirectoryContext, useLoadedDirectory } from "@/components/org/directory";
import { current, orgOf } from "@/components/org/org";
import { Runs } from "@/components/runs/runs";
import { Schedules } from "@/components/schedules/schedules";
import { Settings } from "@/components/settings/settings";
import { Sidebar } from "@/components/sidebar";
import { Spotlight } from "@/components/spotlight/spotlight";
import { Toolbar, ViewTabs } from "@/components/tabs";
import { setDockWidth, useDockWidth } from "@/dock";
import { AdvancedContext } from "@/hooks/advanced";
import { useAgentState } from "@/hooks/agent";
import { type Loaded, useCommand } from "@/hooks/command";
import { useRemembered } from "@/hooks/remembered";
import { ShowingContext, type Shown, useShowRequests, whereShown } from "@/showing";

/**
 * The window: the app itself once the user may use it, or what they must do first (`Door`), with
 * the toasts over either. The account loads quietly, and again as the org's members or settings
 * change, or "everything" does: signing in or out, or a session ending elsewhere, switches the
 * window at once.
 */
export function App() {
	const [account, reloadAccount] = useCommand(api.account, "", {
		topics: ACCOUNT_TOPICS,
		quiet: true,
	});
	return (
		<>
			<Door account={account} onRetry={reloadAccount} />
			<Toasts />
		</>
	);
}

/**
 * What opens, by where the device stands:
 *
 * | account                               | shows                          |
 * | ------------------------------------- | ------------------------------ |
 * | loading                               | the card's skeleton            |
 * | could not be read                     | why, and Try again             |
 * | signed out                            | sign in, or create an account  |
 * | signed in, in no org                  | join or create an org          |
 * | signed in, in an org                  | the backup until done, the app |
 * | unreachable (offline, with a session) | the backup until done, the app |
 */
function Door({
	account,
	onRetry,
}: {
	/** Who is signed in on this device, as it loads. */
	account: Loaded<AccountStanding>;
	/** Reads the account again, after it couldn't be. */
	onRetry: () => Promise<void>;
}) {
	if (account.state === "loading") return <Opening />;
	if (account.state === "failed") return <CouldNotOpen error={account.error} onRetry={onRetry} />;
	const standing = account.data;
	if (standing.state === "signed-out") return <SignInFirst />;
	if (standing.state === "signed-in" && current(standing) === null) {
		return <OrgFirst email={standing.user.email} />;
	}
	return <BackedUp account={standing} onAccountRetry={onRetry} />;
}

/**
 * The app, once this device's data is in the cloud: until then, only the backup
 * (`BackUpFirst`), once, after the update that brings the cloud; the native side holds the same
 * (src-tauri/src/backup.rs).
 */
function BackedUp({
	account,
	onAccountRetry,
}: {
	/** Who is signed in on this device. */
	account: AccountStanding;
	/** Reads the account again, after it couldn't be. */
	onAccountRetry: () => Promise<void>;
}) {
	/**
	 * Whether the backup is needed changes only with who is signed in, which says "everything",
	 * which every loader hears: it shows no topic of its own.
	 */
	const [backup, reloadBackup] = useCommand(api.backup, "", { topics: [] });
	if (backup.state === "loading") return <Opening />;
	if (backup.state === "failed")
		return <CouldNotOpen error={backup.error} onRetry={reloadBackup} />;
	if (backup.data.needed) return <BackUpFirst backup={backup.data} />;
	return <Workspace account={account} onAccountRetry={onAccountRetry} />;
}

/**
 * The app, Linear-style: the sidebar (collapsing to its icons, sidebar.tsx), and beside it the
 * screen picked in it, in its panel (frame.tsx), over a 36px strip at the window's foot (its
 * 28px button 4px under the panel); and the Xsocial agent's panel, which any screen can open
 * (`useAgent`, @xsocial/ui), showing the same chat as the Agent screen, its badge ("↖ Agent") at
 * the strip's right end on every screen. It opens docked, Zed-style, as a column at the window's
 * right in its slot beside the screen, which narrows to make room, as wide as its edge was last
 * dragged (dock.ts); the strip runs under both, so the button stays at the window's right end,
 * open or not:
 *
 *   ┌ sidebar ┐ ┌ the screen ──────────┐┃┌ the agent ┐
 *   └─────────┘ └──────────────────────┘┃└───────────┘
 *                                           (↖ Agent)
 *
 * The window itself never scrolls; the screen does, in its panel. Where the monitor stands is
 * loaded once here, since the sidebar and several screens show it. Where the window is (the
 * screen, and the page open in each screen made of pages, navigation.ts) is remembered, so the
 * app reopens on it (hooks/remembered.ts); a screen since removed opens Leads.
 */
function Workspace({
	account,
	onAccountRetry,
}: {
	/** Who is signed in on this device. */
	account: AccountStanding;
	/** Reads the account again, after it couldn't be. */
	onAccountRetry: () => Promise<void>;
}) {
	const [tab, setTab] = useRemembered("screen", ScreenSchema, "leads");
	const [pages, setPages] = useRemembered("pages", PagesSchema, FIRST_PAGES);
	const [views, setViews] = useRemembered("views", ViewsSchema, FIRST_VIEWS);
	const [status, reloadStatus] = useCommand(api.status, "", { topics: STATUS_TOPICS });
	const directory = useLoadedDirectory(account);
	const [agent, setAgent] = useAgentState();
	const ask = useAsk(setAgent);
	/** Where the agent opens: docked in `slot`, the window's column at its right, `width` wide. */
	const width = useDockWidth();
	const [slot, setSlot] = useState<HTMLElement | null>(null);
	/**
	 * A post, an idea or a lead to show (its card pressed in the agent's chat, found in the
	 * spotlight), held until its page takes it (showing.ts).
	 */
	const [shown, setShown] = useState<Shown | null>(null);
	const taken = useCallback(() => setShown(null), []);
	useShowRequests((request) => {
		const place = whereShown(request.page);
		go(place.screen, place.page);
		setShown(request);
	});

	/**
	 * The chat the Agent screen shows is the agent's panel's, the panel staying as open or shut as
	 * it was.
	 */
	function showChat(view: AgentView) {
		setAgent({ ...view, open: agent.open });
	}

	/**
	 * Opens a screen on `page`, or, pressed in the sidebar itself (no page), on its first page:
	 * Leads on its list, Content on Ideas; and on that page, `view`'s tab when given (the
	 * spotlight's To review), else the one last open. Reopening the app opens on them all again.
	 */
	function go(screen: Tab, page: string | null, view: string | null = null) {
		setTab(screen);
		if (!isPaged(screen)) return;
		const opened = page === null ? FIRST_PAGES[screen] : page;
		setPages(opening(pages, screen, opened));
		if (view !== null) setViews(viewing(views, opened, view));
	}

	return (
		<DirectoryContext.Provider value={directory}>
			<AgentContext.Provider value={ask}>
				<ShowingContext.Provider value={{ shown, taken }}>
					<AdvancedContext.Provider value={isAdvanced(status)}>
						<div className="flex h-screen overflow-hidden bg-canvas">
							<Sidebar screen={tab} pages={pages} onGo={go} status={status} account={account} />
							<Spotlight onGo={go} onAsk={(draft) => ask({ draft, proposalId: null })} />
							<Quoting onQuote={(quote) => quoteToAgent(ask, quote)} />
							<div className="flex min-w-0 flex-1 flex-col">
								<div className="flex min-h-0 flex-1">
									<Frame trail={trailOf(tab, pages, null)} screen={placeOf(tab, pages, views)}>
										<Screen
											tab={tab}
											pages={pages}
											views={views}
											onView={(page, view) => setViews(viewing(views, page, view))}
											status={status}
											account={account}
											agent={agent}
											onTab={go}
											onChat={showChat}
											onSettingsChanged={reloadStatus}
											onAccountRetry={onAccountRetry}
										/>
									</Frame>
									<div ref={setSlot} className="flex shrink-0 empty:hidden" />
								</div>
								<footer className="flex h-9 shrink-0 items-center justify-end pe-2">
									<AgentPanel
										source={SOURCE}
										state={agent}
										onChange={setAgent}
										placement={{ kind: "docked", slot, width, onResize: setDockWidth }}
									/>
								</footer>
							</div>
						</div>
					</AdvancedContext.Provider>
				</ShowingContext.Provider>
			</AgentContext.Provider>
		</DirectoryContext.Provider>
	);
}

/**
 * Text quoted to the agent (@xsocial/ui's quoting.tsx): the agent's panel opened on the chat the
 * user is in, and the quote put in its message box, as a chip, beside what they were writing.
 */
function quoteToAgent(ask: Ask, quote: Quote) {
	ask();
	sendQuote(quote);
}

/**
 * The id of the org this device works in; null while it is unknown (signed out, or the server
 * out of reach).
 */
function orgIdOf(account: AccountStanding): OrgId | null {
	const org = orgOf(account);
	if (org === null) return null;
	return org.id;
}

/** Whether the advanced views show: the setting, once the status is loaded; off until then. */
function isAdvanced(status: Loaded<Status>): boolean {
	if (status.state !== "ready") return false;
	return status.data.advanced;
}

/**
 * What the status shows (eleven requests): the leads monitored, the runs, the settings (the
 * schedule, the token, scheduling, advanced), the counts of activities to review and proposals
 * by state, the queue of schedules, what was engaged with (which settles an activity), and the
 * app's own update. Not the chats, the content, the members, the tags or the companies: the
 * agent tagging leads says "leads", which it does count.
 */
const STATUS_TOPICS: readonly Topic[] = [
	"leads",
	"activities",
	"proposals",
	"schedules",
	"engagements",
	"runs",
	"settings",
	"update",
	"visits",
];

/**
 * Which screen, page and view show, as one key: "content:refs", "leads:activities:feed",
 * "agent".
 */
function placeOf(tab: Tab, pages: Pages, views: Views): string {
	if (!isPaged(tab)) return tab;
	const page = pages[tab];
	if (!isViewed(page)) return `${tab}:${page}`;
	return `${tab}:${page}:${views[page]}`;
}

/** The screen picked in the sidebar, on the page open in it; Leads' for any other. */
function Screen({
	tab,
	pages,
	views,
	onView,
	status,
	account,
	agent,
	onTab,
	onChat,
	onSettingsChanged,
	onAccountRetry,
}: {
	/** The screen picked. */
	tab: Tab;
	/** The page open in each screen made of pages. */
	pages: Pages;
	/** The view open in each page made of views. */
	views: Views;
	/** Opens a view of a page: a tab in the panel's bar pressed. */
	onView: (page: Viewed, view: string) => void;
	/** Where the monitor stands. */
	status: Loaded<Status>;
	/** Who is signed in on this device. */
	account: AccountStanding;
	/** The chat the Agent screen shows. */
	agent: AgentView;
	/** Opens a screen, on a page or its first. */
	onTab: (tab: Tab, page: string | null) => void;
	/** Opens a chat on the Agent screen. */
	onChat: (view: AgentView) => void;
	/** Reloads the status, settling once it has, for Settings' optimistic actions to await. */
	onSettingsChanged: () => Promise<void>;
	/** Reads the account again, after it couldn't be. */
	onAccountRetry: () => Promise<void>;
}) {
	if (tab === "agent") return <AgentScreen view={agent} onChange={onChat} />;
	if (tab === "content") return <Content page={pages.content} org={orgIdOf(account)} />;
	if (tab === "work") return <Work page={pages.work} account={account} />;
	if (tab === "settings") {
		return (
			<Settings
				page={pages.settings}
				status={status}
				onChanged={onSettingsChanged}
				account={account}
				onAccountRetry={onAccountRetry}
			/>
		);
	}
	return (
		<LeadsModule
			page={pages.leads}
			views={views}
			onView={onView}
			status={status}
			account={account}
			onTab={onTab}
		/>
	);
}

/**
 * The Leads module's page open: its own, the leads' list; Companies, Runs and Analytics; and
 * Activities and Schedules, each under its views' tabs in the panel's bar (tabs.tsx).
 */
function LeadsModule({
	page,
	views,
	onView,
	status,
	account,
	onTab,
}: {
	/** The page open in the module. */
	page: LeadsPage;
	/** The view open in each page made of views. */
	views: Views;
	/** Opens a view of a page: a tab in the panel's bar pressed. */
	onView: (page: Viewed, view: string) => void;
	/** Where the monitor stands. */
	status: Loaded<Status>;
	/** Who is signed in on this device. */
	account: AccountStanding;
	/** Opens a screen, on a page or its first. */
	onTab: (tab: Tab, page: string | null) => void;
}) {
	if (page === "leads") return <Leads org={orgOf(account)} />;
	if (page === "companies") return <Companies account={account} />;
	if (page === "runs") return <Runs status={status} />;
	if (page === "analytics") return <Analytics />;
	if (page === "schedules") return <SchedulesPage views={views} onView={onView} status={status} />;
	const tabs = (
		<ViewTabs
			page="activities"
			open={views.activities}
			status={status}
			onView={(view) => onView("activities", view)}
		/>
	);
	return <Activity view={views.activities} tabs={tabs} status={status} onTab={onTab} />;
}

/** Leads › Schedules: its views' tabs on the toolbar, and the view open filling the rest. */
function SchedulesPage({
	views,
	onView,
	status,
}: {
	/** The view open in each page made of views. */
	views: Views;
	/** Opens a view of a page: a tab in the panel's bar pressed. */
	onView: (page: Viewed, view: string) => void;
	/** Where the monitor stands. */
	status: Loaded<Status>;
}) {
	const tabs = (
		<ViewTabs
			page="schedules"
			open={views.schedules}
			status={status}
			onView={(view) => onView("schedules", view)}
		/>
	);
	return (
		<div className="flex h-full flex-col">
			<Toolbar start={tabs} end={null} />
			<div className="min-h-0 flex-1">
				<Schedules view={views.schedules} />
			</div>
		</div>
	);
}
