import { Button, Notice, Page, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { api, attempt, type FeedPage, type FeedQuery, type Lead, type Status } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { ActivityCard } from "@/components/feed/activity";
import { Filters, type View } from "@/components/feed/filters";
import { Review } from "@/components/feed/review";
import { Writing } from "@/components/feed/writing";
import type { Tab } from "@/components/header";
import { Answer } from "@/components/proposals/answer";
import { type Loaded, useCommand } from "@/hooks/command";

// The Activity screen: what the leads did on LinkedIn, with what Xsocial suggests for each. It
// opens on To review, one card per activity to engage with (review.tsx); Writing holds the ones
// whose suggestion is on its way (writing.tsx); the feed's views show every activity, newest
// finds first, each once however many runs found it.
//
// "New" shows what was unseen when it was picked (`openedAt`), not what is unseen now: cards
// count as seen as they are read, and would otherwise drop out of the list mid-read. They are
// gone the next time New is picked or the screen opens.
export function Activity({ status, onTab }: { status: Loaded<Status>; onTab: (tab: Tab) => void }) {
	const [view, setView] = useState<View>("review");
	const [openedAt, setOpenedAt] = useState(() => Date.now());
	const [leadIds, setLeadIds] = useState<string[]>([]);
	const [leads] = useCommand(api.leads);

	function pick(next: View) {
		if (next === "new") setOpenedAt(Date.now());
		setView(next);
	}

	return (
		<Page eyebrow="Collected twice a day, deduplicated" title="Activity">
			<Setup status={status} leads={leads} onTab={onTab} />
			<Filters
				view={view}
				onView={pick}
				leadIds={leadIds}
				onLeads={setLeadIds}
				leads={leads}
				status={status}
			/>
			<Body view={view} leadIds={leadIds} openedAt={openedAt} />
		</Page>
	);
}

function Body({ view, leadIds, openedAt }: { view: View; leadIds: string[]; openedAt: number }) {
	if (view === "review") return <Review />;
	if (view === "writing") return <Writing />;
	const query = feedQuery({ view, leadIds, openedAt });
	return <Feed key={JSON.stringify(query)} query={query} isNew={view === "new"} />;
}

// The feed's first page for one of its views: New is what was new as of when it was picked; the
// others show everything, of one kind or all. No lead chosen means every lead.
function feedQuery({
	view,
	leadIds,
	openedAt,
}: {
	view: Exclude<View, "review" | "writing">;
	leadIds: string[];
	openedAt: number;
}): FeedQuery {
	if (view === "new") return { kind: null, leadIds, from: null, newAsOf: openedAt };
	if (view === "all") return { kind: null, leadIds, from: null, newAsOf: null };
	return { kind: view, leadIds, from: null, newAsOf: null };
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

// The first page of the feed for this query, then further pages on demand. Refreshed when a
// run finds something; the query's key in Activity starts it afresh, with no extra pages, when
// it changes.
function Feed({ query, isNew }: { query: FeedQuery; isNew: boolean }) {
	const key = JSON.stringify(query);
	const [first] = useCommand(() => api.feed(query), key);
	// The pages loaded after the first, in order.
	const [more, setMore] = useState<FeedPage[]>([]);

	if (first.state === "loading") return <FeedSkeleton />;
	if (first.state === "failed") return <Unavailable what="the feed" />;

	const pages = [first.data, ...more];
	const activities = pages.flatMap((page) => page.activities);
	// The last page loaded says where the next one starts; pages always has the first.
	const next = pages.at(-1)?.next ?? null;

	async function loadMore(from: string) {
		await attempt(async () => {
			const page = await api.feed({ ...query, from });
			setMore((loaded) => [...loaded, page]);
		});
	}

	if (activities.length === 0) return <Empty isNew={isNew} />;
	return (
		<div className="flex flex-col gap-3">
			{activities.map((activity) => (
				<ActivityCard key={activity.id} activity={activity}>
					<Answer activity={activity} />
				</ActivityCard>
			))}
			<LoadMore next={next} onLoad={loadMore} />
		</div>
	);
}

function LoadMore({ next, onLoad }: { next: string | null; onLoad: (from: string) => void }) {
	if (next === null) return null;
	return (
		<Button variant="ghost" className="self-center" onClick={() => onLoad(next)}>
			Load more
		</Button>
	);
}

function Empty({ isNew }: { isNew: boolean }) {
	if (isNew) {
		return (
			<p className="py-12 text-center text-body-md text-mute">
				You're all caught up. Everything collected so far is under All.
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
