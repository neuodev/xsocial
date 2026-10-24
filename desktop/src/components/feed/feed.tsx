import { More, Notice, Page, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { api, type FeedQuery, type Importance, type Lead, type Status } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { ActivityCard } from "@/components/feed/activity";
import { Filters, feedKind, type Narrowed } from "@/components/feed/filters";
import { Review, Snoozed } from "@/components/feed/review";
import { Writing } from "@/components/feed/writing";
import { Answer } from "@/components/proposals/answer";
import type { Tab } from "@/components/sidebar";
import { type Loaded, useCommand } from "@/hooks/command";
import { usePages } from "@/hooks/pages";

// The Activity screen: what the leads did on LinkedIn, with what Xsocial suggests for each. It
// opens on To review, one card per activity to engage with (review.tsx); Writing holds the ones
// whose suggestion is on its way (writing.tsx); the feed's views show every activity, newest
// finds first, each once however many runs found it.
// The pills pick the view, and the sub-tabs under them one level of importance (filters.tsx).
export function Activity({ status, onTab }: { status: Loaded<Status>; onTab: (tab: Tab) => void }) {
	const [narrowed, setNarrowed] = useState<Narrowed>(OPENED);
	const [leads] = useCommand(api.leads);

	return (
		<Page eyebrow="Collected twice a day, deduplicated" title="Activity">
			<Setup status={status} leads={leads} onTab={onTab} />
			<Filters narrowed={narrowed} onNarrow={setNarrowed} leads={leads} status={status} />
			<Body narrowed={narrowed} />
		</Page>
	);
}

// What the screen opens on: To review, every level.
const OPENED: Narrowed = { view: "review", leadIds: [], importance: null, snoozed: false };

function Body({ narrowed }: { narrowed: Narrowed }) {
	const { view, leadIds, importance, snoozed } = narrowed;
	if (view === "review" && snoozed) return <Snoozed />;
	if (view === "review") return <Review importance={importance} />;
	if (view === "writing") return <Writing />;
	const query: FeedQuery = { kind: feedKind(view), leadIds, importance, from: null };
	return <Feed key={JSON.stringify(query)} query={query} />;
}

// What still stops the monitor from running, and where to fix it.
function Setup({
	status,
	leads,
	onTab,
}: {
	status: Loaded<Status>;
	leads: Loaded<Lead[]>;
	onTab: (tab: Tab) => void;
}) {
	if (status.state === "ready" && status.data.apifyTokenHint === null) {
		return (
			<Notice tone="warning" title="Connect Apify to start monitoring">
				Add your Apify API token in{" "}
				<LinkButton onClick={() => onTab("settings")}>Settings</LinkButton>.
			</Notice>
		);
	}
	if (leads.state === "ready" && leads.data.length === 0) {
		return (
			<Notice tone="info" title="Nobody to monitor yet">
				Add the LinkedIn profiles you want to follow in{" "}
				<LinkButton onClick={() => onTab("leads")}>Leads</LinkButton>.
			</Notice>
		);
	}
	return null;
}

function LinkButton({ onClick, children }: { onClick: () => void; children: string }) {
	return (
		<button type="button" className="text-link hover:text-link-deep" onClick={onClick}>
			{children}
		</button>
	);
}

// The feed for this query, newest first, a page at a time as it scrolls (hooks/pages.ts), and
// loaded again when a run finds something; the query's key in Activity starts it afresh when it
// changes.
function Feed({ query }: { query: FeedQuery }) {
	const [feed, more] = usePages(
		async (from) => {
			const page = await api.feed({ ...query, from });
			return { items: page.activities, next: page.next, total: null };
		},
		JSON.stringify(query),
		(activity) => activity.id,
	);

	if (feed.state === "loading") return <FeedSkeleton />;
	if (feed.state === "failed") return <Unavailable what="the feed" />;
	if (feed.data.items.length === 0) return <Empty importance={query.importance} />;
	return (
		<div className="flex flex-col gap-3">
			{feed.data.items.map((activity) => (
				<ActivityCard key={activity.id} activity={activity}>
					<Answer activity={activity} />
				</ActivityCard>
			))}
			<More next={feed.data.next} onMore={more}>
				<FeedSkeleton />
			</More>
		</div>
	);
}

// Nothing in the feed, at any level or at the one open.
function Empty({ importance }: { importance: Importance | null }) {
	if (importance !== null) {
		return (
			<p className="py-12 text-center text-body-md text-mute">
				Nothing of {importance} importance here.
			</p>
		);
	}
	return (
		<p className="py-12 text-center text-body-md text-mute">
			Nothing yet. Activity shows up here after the next run.
		</p>
	);
}

// Three cards in the shape of activities.
function FeedSkeleton() {
	return (
		<div className="flex flex-col gap-3">
			<Skeleton className="h-28 w-full rounded-md" label="Loading activity" />
			<Skeleton className="h-28 w-full rounded-md" />
			<Skeleton className="h-28 w-full rounded-md" />
		</div>
	);
}
