import { z } from "zod";

import { SECTIONS as CONTENT_PAGES } from "@/components/content/sections";
import { SECTIONS as WORK_PAGES } from "@/components/issues/sections";
import { SECTIONS as SETTINGS_PAGES } from "@/components/settings/sections";

/**
 * The sidebar's screens: the agent's, across everything; then the modules, each made of its
 * pages; then Settings.
 */
export const TABS = ["agent", "leads", "content", "work", "settings"] as const;

/** One of the sidebar's screens. */
export type Tab = (typeof TABS)[number];

/** Each screen's name, as its sidebar row and the bar's path read it. */
export const TAB_LABELS: Record<Tab, string> = {
	agent: "Agent",
	leads: "Leads",
	content: "Content",
	work: "Work",
	settings: "Settings",
};

/*
 * Where the window is, Linear-style, as a file system: a module, the page open in it, nested
 * under it in the sidebar, and for a page of views, the view open, a tab in the panel's bar
 * (Linear's All issues · Active · Backlog over a team's issues):
 *
 *   Agent
 *   Leads/                  ← its row opens the leads' list itself: "Leads"
 *   ├── Companies           ← the companies followed, each opening its page
 *   ├── Activities          ← tabs: To review · Writing · Feed
 *   ├── Schedules           ← tabs: Queue · Published · Failed
 *   ├── Runs
 *   └── Analytics
 *   Content/
 *   ├── Ideas … Strategy
 *   Work/
 *   ├── My issues … Projects
 *   Settings/
 *   ├── Account … App
 *
 * A screen pressed opens on its first page (Leads on its list, Content on Ideas); the screen,
 * the page and each page's view open are remembered, so the app reopens on them.
 */

/** The Leads module's pages: its own (`leads`, the list its row opens), then those under it. */
export const LEADS_PAGES = [
	"leads",
	"companies",
	"activities",
	"schedules",
	"runs",
	"analytics",
] as const;
export { CONTENT_PAGES, SETTINGS_PAGES, WORK_PAGES };

/** A page of the Leads module. */
export type LeadsPage = (typeof LEADS_PAGES)[number];
/** A page of the Content module. */
export type ContentPage = (typeof CONTENT_PAGES)[number];
/** A page of the Work module. */
export type WorkPage = (typeof WORK_PAGES)[number];
/** A page of Settings. */
export type SettingsPage = (typeof SETTINGS_PAGES)[number];

/** The page open in each screen made of pages. */
export type Pages = {
	/** The Leads module's: its list, Companies, Activities… */
	leads: LeadsPage;
	/** The Content module's: Ideas, Drafts… */
	content: ContentPage;
	/** The Work module's: My issues, Active… */
	work: WorkPage;
	/** Settings': Account, Org… */
	settings: SettingsPage;
};

/** The screens made of pages. */
export type Paged = keyof Pages;

/** What each screen made of pages opens on the first time, and when its row is pressed. */
export const FIRST_PAGES: Pages = {
	leads: "leads",
	content: "ideas",
	work: "mine",
	settings: "account",
};

/**
 * The page a module's row opens as the module itself, listed under no row and named by the
 * module alone ("Leads", never "Leads › Leads"); none for a module opening on a page of its own.
 */
const ROOT_PAGE_BY_SCREEN: Partial<Pages> = { leads: "leads" };

/**
 * The pages remembered. Those kept from before the modules (an `activity` and a `schedules`
 * screen), or with Settings on a page since removed, no longer fit, so a window updated opens
 * once on the first pages.
 */
export const PagesSchema: z.ZodType<Pages> = z.strictObject({
	leads: z.enum(LEADS_PAGES),
	content: z.enum(CONTENT_PAGES),
	work: z.enum(WORK_PAGES),
	settings: z.enum(SETTINGS_PAGES),
});

/**
 * The screen remembered. One since removed (the Browser screen's "browser") no longer fits, so
 * the window opens on its first screen instead (hooks/remembered.ts).
 */
export const ScreenSchema = z.enum(TABS);

/**
 * Each screen's pages under its row, in the sidebar's order, with their names; its root page
 * (`ROOT_PAGE_BY_SCREEN`) is its row's own.
 */
export const PAGE_LABELS: { [S in Paged]: { page: Pages[S]; label: string }[] } = {
	leads: [
		{ page: "companies", label: "Companies" },
		{ page: "activities", label: "Activities" },
		{ page: "schedules", label: "Schedules" },
		{ page: "runs", label: "Runs" },
		{ page: "analytics", label: "Analytics" },
	],
	content: [
		{ page: "ideas", label: "Ideas" },
		{ page: "drafts", label: "Drafts" },
		{ page: "scheduled", label: "Scheduled" },
		{ page: "published", label: "Published" },
		{ page: "insights", label: "Insights" },
		{ page: "refs", label: "Refs" },
		{ page: "assets", label: "Assets" },
		{ page: "channels", label: "Channels" },
		{ page: "strategy", label: "Strategy" },
	],
	work: [
		{ page: "mine", label: "My issues" },
		{ page: "active", label: "Active" },
		{ page: "backlog", label: "Backlog" },
		{ page: "all", label: "All issues" },
		{ page: "projects", label: "Projects" },
	],
	settings: [
		{ page: "account", label: "Account" },
		{ page: "org", label: "Org" },
		{ page: "collection", label: "Collection" },
		{ page: "linkedin", label: "LinkedIn health" },
		{ page: "publishing", label: "Publishing" },
		{ page: "publora", label: "Publora" },
		{ page: "ai", label: "AI" },
		{ page: "skills", label: "Skills" },
		{ page: "github", label: "GitHub" },
		{ page: "app", label: "App" },
	],
};

/** Activities' views, each a tab in the panel's bar, listing the activities by where they stand. */
export const ACTIVITY_VIEWS = ["review", "writing", "feed"] as const;
/** Schedules' views, each a tab in the panel's bar, listing the schedules by where they stand. */
export const SCHEDULE_VIEWS = ["queue", "published", "failed"] as const;

/** One of Activities' views. */
export type ActivityView = (typeof ACTIVITY_VIEWS)[number];
/** One of Schedules' views. */
export type ScheduleView = (typeof SCHEDULE_VIEWS)[number];

/** The view open in each page made of views. */
export type Views = {
	/** Activities': To review, Writing or Feed. */
	activities: ActivityView;
	/** Schedules': Queue, Published or Failed. */
	schedules: ScheduleView;
};

/** The pages made of views. */
export type Viewed = keyof Views;

/** What each page made of views opens on the first time. */
export const FIRST_VIEWS: Views = { activities: "review", schedules: "queue" };

/** The views remembered; one no longer fitting opens on the first views. */
export const ViewsSchema: z.ZodType<Views> = z.strictObject({
	activities: z.enum(ACTIVITY_VIEWS),
	schedules: z.enum(SCHEDULE_VIEWS),
});

/** Each page's views, in the bar's order, with their names. */
export const VIEW_LABELS: { [P in Viewed]: { view: Views[P]; label: string }[] } = {
	activities: [
		{ view: "review", label: "To review" },
		{ view: "writing", label: "Writing" },
		{ view: "feed", label: "Feed" },
	],
	schedules: [
		{ view: "queue", label: "Queue" },
		{ view: "published", label: "Published" },
		{ view: "failed", label: "Failed" },
	],
};

/** Whether a screen is made of pages: Leads, not Agent. */
export function isPaged(screen: Tab): screen is Paged {
	return screen in FIRST_PAGES;
}

/** Whether a page is made of views: Activities, not Runs. */
export function isViewed(page: string): page is Viewed {
	return page in FIRST_VIEWS;
}

/** The pages under a screen's row, as loose pairs the sidebar lists; none for a screen of one page. */
export function pagesOf(screen: Tab): { page: string; label: string }[] {
	if (!isPaged(screen)) return [];
	return PAGE_LABELS[screen];
}

/** The views of a page, as loose pairs the spotlight lists; none for a page of one view. */
export function viewsOf(page: string): { view: string; label: string }[] {
	if (!isViewed(page)) return [];
	return VIEW_LABELS[page];
}

/**
 * The path the panel's bar shows: the screen, the page open in it but its root, and what is
 * open in that (a lead's name), each given. A page's view is no step: its tab shows it.
 *
 * | screen  | pages              | detail   | trail                  |
 * | ------- | ------------------ | -------- | ---------------------- |
 * | content | content: refs      | none     | Content › Refs         |
 * | leads   | leads: activities  | none     | Leads › Activities     |
 * | leads   | leads: leads       | Jane Doe | Leads › Jane Doe       |
 * | agent   | any                | none     | Agent                  |
 */
export function trailOf(screen: Tab, pages: Pages, detail: string | null): string[] {
	const page = pageLabel(screen, pages);
	return [TAB_LABELS[screen], ...presentOf(page), ...presentOf(detail)];
}

/** A step of the trail that may be missing, as the steps it adds: itself, or none. */
function presentOf(step: string | null): string[] {
	if (step === null) return [];
	return [step];
}

/**
 * `pages` with `page` open in `screen`, when it is one of its pages; as they were otherwise (a
 * screen of one page, a page it doesn't have).
 *
 * | screen  | page     | pages              |
 * | ------- | -------- | ------------------ |
 * | content | refs     | content: refs      |
 * | leads   | runs     | leads: runs        |
 * | content | runs     | as they were       |
 * | agent   | anything | as they were       |
 */
export function opening(pages: Pages, screen: Tab, page: string): Pages {
	if (!isPaged(screen)) return pages;
	const opened = PagesSchema.safeParse({ ...pages, [screen]: page });
	if (!opened.success) return pages;
	return opened.data;
}

/**
 * `views` with `view` open in `page`, when it is one of its views; as they were otherwise.
 *
 * | page       | view     | views                |
 * | ---------- | -------- | -------------------- |
 * | activities | feed     | activities: feed     |
 * | schedules  | feed     | as they were         |
 * | runs       | anything | as they were         |
 */
export function viewing(views: Views, page: string, view: string): Views {
	if (!isViewed(page)) return views;
	const viewed = ViewsSchema.safeParse({ ...views, [page]: view });
	if (!viewed.success) return views;
	return viewed.data;
}

/** Whether `page` is its screen's root, the page its row opens (Leads' list). */
export function isRoot(screen: Tab, page: string): boolean {
	if (!isPaged(screen)) return false;
	return ROOT_PAGE_BY_SCREEN[screen] === page;
}

/** The name of the page open in `screen`; null for a screen of one page, or its root. */
function pageLabel(screen: Tab, pages: Pages): string | null {
	if (!isPaged(screen)) return null;
	const open: string = pages[screen];
	const labelled = pagesOf(screen).find((entry) => entry.page === open);
	if (labelled === undefined) return null;
	return labelled.label;
}
