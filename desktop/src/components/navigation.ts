import { z } from "zod";

import { SECTIONS as CONTENT_PAGES } from "@/components/content/sections";
import { SECTIONS as WORK_PAGES } from "@/components/issues/sections";
import { SECTIONS as SETTINGS_PAGES } from "@/components/settings/sections";

// The sidebar's screens, the agent's first.
export const TABS = [
	"agent",
	"activity",
	"schedules",
	"leads",
	"content",
	"work",
	"runs",
	"analytics",
	"settings",
] as const;
export type Tab = (typeof TABS)[number];

export const TAB_LABELS: Record<Tab, string> = {
	agent: "Agent",
	activity: "Activity",
	schedules: "Schedules",
	leads: "Leads",
	content: "Content",
	work: "Work",
	runs: "Runs",
	analytics: "Analytics",
	settings: "Settings",
};

// Where the window is, Linear-style: a screen of the sidebar and, for a screen made of pages,
// the page open in it, nested under it in the sidebar and named after it in the panel's bar:
//
//   ▢ Activity                      Activity › To review
//       To review
//       Writing
//       Feed
//   ▢ Content                       Content › Refs
//       Ideas
//       Drafts
//       Refs
//       Assets
//       Channels
//       Strategy
//   ▢ Work                          Work › Backlog
//       My issues
//       Active
//       Backlog
//       All issues
//       Projects
//
// The other screens (Agent, Leads, Runs, Analytics) are one page each. A screen pressed in the sidebar
// opens on its first page (Activity on To review); the screen and page open are remembered, so
// the app reopens on them.

export const ACTIVITY_PAGES = ["review", "writing", "feed"] as const;
export const SCHEDULE_PAGES = ["queue", "published", "failed"] as const;
export { CONTENT_PAGES, SETTINGS_PAGES, WORK_PAGES };

export type ActivityPage = (typeof ACTIVITY_PAGES)[number];
export type SchedulePage = (typeof SCHEDULE_PAGES)[number];
export type ContentPage = (typeof CONTENT_PAGES)[number];
export type WorkPage = (typeof WORK_PAGES)[number];
export type SettingsPage = (typeof SETTINGS_PAGES)[number];

// The page open in each screen made of pages.
export type Pages = {
	activity: ActivityPage;
	schedules: SchedulePage;
	content: ContentPage;
	work: WorkPage;
	settings: SettingsPage;
};

// The screens made of pages.
export type Paged = keyof Pages;

// What each opens on the first time.
export const FIRST_PAGES: Pages = {
	activity: "review",
	schedules: "queue",
	content: "ideas",
	work: "mine",
	settings: "account",
};

// The pages remembered from before Work came (`work` missing) still read, opening Work on its
// first page: a window updated keeps the screen and pages it had open.
export const PagesSchema: z.ZodType<Pages> = z.strictObject({
	activity: z.enum(ACTIVITY_PAGES),
	schedules: z.enum(SCHEDULE_PAGES),
	content: z.enum(CONTENT_PAGES),
	work: z.enum(WORK_PAGES).default(FIRST_PAGES.work),
	settings: z.enum(SETTINGS_PAGES),
});

export const ScreenSchema = z.enum(TABS);

// Each screen's pages, in the sidebar's order, with their names.
export const PAGE_LABELS: { [S in Paged]: { page: Pages[S]; label: string }[] } = {
	activity: [
		{ page: "review", label: "To review" },
		{ page: "writing", label: "Writing" },
		{ page: "feed", label: "Feed" },
	],
	schedules: [
		{ page: "queue", label: "Queue" },
		{ page: "published", label: "Published" },
		{ page: "failed", label: "Failed" },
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
		{ page: "publishing", label: "Publishing" },
		{ page: "ai", label: "AI" },
		{ page: "skills", label: "Skills" },
		{ page: "github", label: "GitHub" },
		{ page: "app", label: "App" },
	],
};

// Whether a screen is made of pages.
export function isPaged(screen: Tab): screen is Paged {
	return screen in FIRST_PAGES;
}

// The names of a screen made of pages, with their pages, as loose pairs the sidebar lists; none
// for a screen of one page.
export function pagesOf(screen: Tab): { page: string; label: string }[] {
	if (!isPaged(screen)) return [];
	return PAGE_LABELS[screen];
}

// The path the panel's bar shows: the screen, the page open in it, and what is open in that
// (a lead's name), each given.
//
// | screen    | pages                  | detail     | trail                     |
// | --------- | ---------------------- | ---------- | ------------------------- |
// | content   | content: refs          | none       | Content › Refs            |
// | activity  | activity: feed         | none       | Activity › Feed           |
// | leads     | any                    | Jane Doe   | Leads › Jane Doe          |
// | analytics | any                    | none       | Analytics                 |
export function trailOf(screen: Tab, pages: Pages, detail: string | null): string[] {
	const trail = [TAB_LABELS[screen]];
	const page = pageLabel(screen, pages);
	if (page !== null) trail.push(page);
	if (detail !== null) trail.push(detail);
	return trail;
}

// `pages` with `page` open in `screen`, when it is one of its pages; as they were otherwise (a
// screen of one page, a page it doesn't have).
//
// | screen  | page     | pages              |
// | ------- | -------- | ------------------ |
// | content | refs     | content: refs      |
// | content | insights | as they were       |
// | leads   | anything | as they were       |
export function opening(pages: Pages, screen: Tab, page: string): Pages {
	if (!isPaged(screen)) return pages;
	const next = PagesSchema.safeParse({ ...pages, [screen]: page });
	if (!next.success) return pages;
	return next.data;
}

// The name of the page open in `screen`; null for a screen of one page.
function pageLabel(screen: Tab, pages: Pages): string | null {
	if (!isPaged(screen)) return null;
	const open: string = pages[screen];
	const found = pagesOf(screen).find((each) => each.page === open);
	if (found === undefined) return null;
	return found.label;
}
