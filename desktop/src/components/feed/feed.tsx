import { EmptyState, FilterBar, More, Skeleton } from "@xsocial/ui";
import { cva, type VariantProps } from "class-variance-authority";
import type { ReactNode } from "react";

import {
	type Activity as ActivityData,
	api,
	type FeedQuery,
	type Importance,
	type Lead,
	type Status,
} from "@/api";
import type { Topic } from "@/changes";
import { Unavailable } from "@/components/common/unavailable";
import { CoffeeArt } from "@/components/content/art";
import { ActivityCard } from "@/components/feed/activity";
import {
	FIRST_KEPT,
	Filters,
	feedKind,
	KeptSchema,
	keptOf,
	type Narrowed,
	narrowedOf,
	useActivityFilters,
} from "@/components/feed/filters";
import { Archived, Review, Snoozed } from "@/components/feed/review";
import { Writing } from "@/components/feed/writing";
import type { ActivityView, Tab } from "@/components/navigation";
import { Answer } from "@/components/proposals/answer";
import { Toolbar } from "@/components/tabs";
import { type Loaded, useCommand } from "@/hooks/command";
import { usePages } from "@/hooks/pages";
import { useRemembered } from "@/hooks/remembered";

/**
 * What a page of the feed (`Activity`) holds, as topics: each activity, settled or archived, its
 * importance and tags ("activities"; "tags" for a tag renamed); those a run found, and its posts'
 * counts ("runs"); its summary, importance and tags as its proposal was written, and where the
 * proposal stands ("proposals"); and its lead archived, which says "activities" too. Each card's
 * suggestion loads itself (answer.tsx).
 *
 * Not "leads", though a card shows its lead's name and picture: those change with a run's
 * look-up ("runs") or, rarely, by hand, while every tag the agent puts on a lead says "leads",
 * and tagging 40 leads reloaded the feed 40 times.
 */
const FEED_TOPICS: readonly Topic[] = ["tags", "activities", "proposals", "runs"];

/**
 * Leads › Activities: what the leads did on LinkedIn, with what Xsocial suggests for each. Its
 * views, Linear's tabs on the toolbar under the panel's bar (navigation.ts, tabs.tsx): To review,
 * Linear's Inbox, a list of the activities to engage with beside the one open (review.tsx,
 * inbox.tsx); Writing, the ones whose suggestion is on its way (writing.tsx); the Feed, every
 * activity, newest finds first, each once however many runs found it, of a kind. What narrows
 * the view open is behind the filter button at the toolbar's end (filters.tsx), and what is
 * applied in Linear's filter bar under it. It fills the panel, Linear-style:
 *
 *   Leads › Activities                                                 ← the bar: the path
 *   ──────────────────────────────────────────────────────────────────
 *   (To review 3) ( Writing 1 ) ( Feed )                           (≡) ← the toolbar
 *   ╭ [▥ Importance │ is │ High │ ✕] +                         Clear ╮ ← while a filter is on
 *   ● Connect Apify to start monitoring — add your token in Settings     ← while it can't run
 *   the page: To review's list and the activity open; Writing's and the Feed's cards
 */
export function Activity({
	view,
	tabs,
	status,
	onTab,
}: {
	/** The view open: To review, Writing, or one of the Feed's kinds. */
	view: ActivityView;
	/** Its views' tabs, at the start of its toolbar (tabs.tsx). */
	tabs: ReactNode;
	/** The app's status, for what still stops the monitor from running. */
	status: Loaded<Status>;
	/** Opens another screen, on `page` (its first for null). */
	onTab: (tab: Tab, page: string | null) => void;
}) {
	const [kept, setKept] = useRemembered("activity", KeptSchema, FIRST_KEPT);
	const [leads] = useCommand(api.leads, "", { topics: ["leads"] });
	const narrowed = narrowedOf(view, kept);

	/** Narrows the view open, keeping what it narrows to across launches. */
	const onNarrow = (next: Narrowed) => setKept(keptOf(next, kept));

	/** The view's filters, for the toolbar's filter button and the filter bar under it. */
	const groups = useActivityFilters({ narrowed, onNarrow, status });

	return (
		<div className="flex h-full flex-col">
			<Toolbar
				start={tabs}
				end={<Filters narrowed={narrowed} onNarrow={onNarrow} leads={leads} groups={groups} />}
			/>
			<FilterBar groups={groups} />
			<Setup status={status} leads={leads} onTab={onTab} />
			<Body narrowed={narrowed} />
		</div>
	);
}

/**
 * The page open: To review (or its Snoozed or Archived) as an inbox filling the rest of the
 * panel; Writing and the Feed as cards, scrolling under the filters.
 */
function Body({ narrowed }: { narrowed: Narrowed }) {
	if (narrowed.view === "review" && narrowed.shelf === "snoozed") return <Snoozed />;
	if (narrowed.view === "review" && narrowed.shelf === "archived") return <Archived />;
	if (narrowed.view === "review") return <Review importance={narrowed.importance} />;
	if (narrowed.view === "writing")
		return (
			<Scrolling>
				<Writing />
			</Scrolling>
		);

	/** The Feed's query: its kind, leads and level, from its first page. */
	const query: FeedQuery = {
		kind: feedKind(narrowed.view),
		leadIds: narrowed.leadIds,
		importance: narrowed.importance,
		from: null,
	};
	return (
		<Scrolling>
			<Feed key={JSON.stringify(query)} query={query} />
		</Scrolling>
	);
}

/**
 * A page of cards, scrolling on its own under the filters, at the width a post reads well at:
 * 42rem (672px), the inbox's activity open's, narrower than a screen's page (56rem), whose lines
 * of text grow too long to follow. At least as tall as what it scrolls in, so an empty state
 * stands in its middle.
 */
function Scrolling({ children }: { children: ReactNode }) {
	return (
		<div className="min-h-0 flex-1 overflow-y-auto">
			<div className="mx-auto flex min-h-full w-full max-w-2xl flex-col gap-4 px-6 py-8">
				{children}
			</div>
		</div>
	);
}

/**
 * What still stops the monitor from running, and where to fix it, as one line over the page,
 * Linear's banner: a dot, what is missing, and the screen to fix it on.
 *
 *   ● Connect Apify to start monitoring — add your Apify API token in Settings
 */
function Setup({
	status,
	leads,
	onTab,
}: {
	/** The app's status: no Apify token saved stops every run. */
	status: Loaded<Status>;
	/** The leads: none leaves nobody to monitor. */
	leads: Loaded<Lead[]>;
	/** Opens the screen to fix it on. */
	onTab: (tab: Tab, page: string | null) => void;
}) {
	if (status.state === "ready" && status.data.apifyTokenHint === null) {
		return (
			<Banner tone="warning" title="Connect Apify to start monitoring">
				add your Apify API token in{" "}
				<LinkButton onClick={() => onTab("settings", "collection")}>Settings</LinkButton>
			</Banner>
		);
	}
	if (leads.state === "ready" && leads.data.length === 0) {
		return (
			<Banner tone="info" title="Nobody to monitor yet">
				add the LinkedIn profiles you want to follow in{" "}
				<LinkButton onClick={() => onTab("leads", "leads")}>Leads</LinkButton>
			</Banner>
		);
	}
	return null;
}

/** The banner's line, washed in its tone: amber for a warning, the soft grey for news. */
const banner = cva(
	"flex h-9 shrink-0 items-center gap-2 border-hairline border-b px-6 text-body-sm text-body",
	{
		variants: {
			tone: {
				warning: "bg-warning-soft",
				info: "bg-hairline-soft",
			},
		},
	},
);

/** The banner's dot, in its tone: amber for a warning, the link blue for news. */
const dot = cva("size-1.5 shrink-0 rounded-full", {
	variants: {
		tone: {
			warning: "bg-warning",
			info: "bg-link",
		},
	},
});

/**
 * One line over the page, Linear's banner: a dot in its tone, its title, then `children`, what to
 * do about it.
 *
 *   ● Nobody to monitor yet — add the LinkedIn profiles you want to follow in Leads
 */
function Banner({
	tone,
	title,
	children,
}: {
	/** How pressing it is: a warning, or news. */
	tone: NonNullable<VariantProps<typeof banner>["tone"]>;
	/** What is missing, in ink. */
	title: string;
	/** What to do about it, cut short with "…" past the line's width. */
	children: ReactNode;
}) {
	return (
		<p role="status" className={banner({ tone })}>
			<span aria-hidden="true" className={dot({ tone })} />
			<span className="text-label-sm text-ink">{title}</span>
			<span className="text-mute">—</span>
			<span className="truncate">{children}</span>
		</p>
	);
}

/** A word in a banner's line that opens the screen it names: "Settings", "Leads". */
function LinkButton({ onClick, children }: { onClick: () => void; children: string }) {
	return (
		<button type="button" className="text-link hover:text-link-deep" onClick={onClick}>
			{children}
		</button>
	);
}

/**
 * The feed for this query, newest first, a page at a time as it scrolls (hooks/pages.ts), and
 * loaded again when a run finds something; the query's key in Activity starts it afresh when it
 * changes. Each card's suggestion holds what is done to it until the feed loads again (answer.tsx).
 */
function Feed({ query }: { query: FeedQuery }) {
	const [feed, more, reload] = usePages(
		/** A page of the feed from `from` on, as `usePages` reads one. */
		async (from) => {
			const page = await api.feed({ ...query, from });
			return { items: page.activities, next: page.next, total: null };
		},
		JSON.stringify(query),
		{ id: (activity) => activity.id, topics: FEED_TOPICS },
	);

	if (feed.state === "loading") return <FeedSkeleton />;
	if (feed.state === "failed") return <Unavailable what="the feed" />;
	if (feed.data.items.length === 0) return <Empty importance={query.importance} />;
	return (
		<div className="flex flex-col gap-3">
			{feed.data.items.map((activity) => (
				<FeedCard key={activity.id} activity={activity} reload={reload} />
			))}
			<More next={feed.data.next} onMore={more}>
				<FeedSkeleton />
			</More>
		</div>
	);
}

/** One activity of the feed, its suggestion below it, held until the feed loads again. */
function FeedCard({
	activity,
	reload,
}: {
	/** The activity the card shows. */
	activity: ActivityData;
	/** Loads the feed again, settling once it has. */
	reload: () => Promise<void>;
}) {
	return (
		<ActivityCard activity={activity}>
			<Answer activity={activity} reload={reload} />
		</ActivityCard>
	);
}

/**
 * Nothing in the feed, at any level or at the one open: the coffee on its tile, in the middle of
 * the rest of the panel.
 */
function Empty({ importance }: { importance: Importance | null }) {
	if (importance !== null) {
		return (
			<EmptyState
				art={<CoffeeArt />}
				title="Nothing here"
				text={`Nothing of ${importance} importance in the feed.`}
			/>
		);
	}
	return (
		<EmptyState
			art={<CoffeeArt />}
			title="Nothing yet"
			text="Your leads' posts, comments and reactions show up here after the next run."
		/>
	);
}

/** Three cards in the shape of activities. */
function FeedSkeleton() {
	return (
		<div className="flex flex-col gap-3">
			<Skeleton className="h-28 w-full rounded-md" label="Loading activity" />
			<Skeleton className="h-28 w-full rounded-md" />
			<Skeleton className="h-28 w-full rounded-md" />
		</div>
	);
}
