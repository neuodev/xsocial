import { useState } from "react";

import { api, attempt, type FeedPage, type Kind, type Lead, type Status } from "@/api";
import { Button } from "@/components/common/button";
import { Notice } from "@/components/common/notice";
import { Page } from "@/components/common/page";
import { Skeleton } from "@/components/common/skeleton";
import { Unavailable } from "@/components/common/unavailable";
import { ActivityCard } from "@/components/feed/activity";
import { Filters } from "@/components/feed/filters";
import type { Tab } from "@/components/header";
import { Answer } from "@/components/proposals/answer";
import { type Loaded, useCommand } from "@/hooks/command";

// The Activity screen: what the leads did on LinkedIn, newest finds first, each shown once
// however many runs found it.
export function Activity({ status, onTab }: { status: Loaded<Status>; onTab: (tab: Tab) => void }) {
	const [kind, setKind] = useState<Kind | null>(null);
	const [leadId, setLeadId] = useState<string | null>(null);
	const [leads] = useCommand(api.leads);

	return (
		<Page eyebrow="Collected twice a day, deduplicated" title="Activity">
			<Setup status={status} leads={leads} onTab={onTab} />
			<Filters kind={kind} onKind={setKind} leadId={leadId} onLead={setLeadId} leads={leads} />
			<Feed key={`${kind}-${leadId}`} kind={kind} leadId={leadId} />
		</Page>
	);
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

// The first page of the feed for these filters, then further pages on demand. Refreshed when a
// run finds something; the filters' key in Activity starts it afresh, with no extra pages, when
// they change.
function Feed({ kind, leadId }: { kind: Kind | null; leadId: string | null }) {
	const [first] = useCommand(() => api.feed({ kind, leadId, from: null }), `${kind}-${leadId}`);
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
			const page = await api.feed({ kind, leadId, from });
			setMore((loaded) => [...loaded, page]);
		});
	}

	if (activities.length === 0) return <Empty />;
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

function Empty() {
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
