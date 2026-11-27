import { type Lead, safe } from "@xsocial/common";
import {
	Avatar,
	More,
	Notice,
	Skeleton,
	StageMark,
	toast,
	Unavailable,
	usePages,
} from "@xsocial/ui";
import { useCallback, useEffect, useState } from "react";

import { usePanelHost } from "@/panel/views/host";
import { useGate } from "@/panel/views/review/load";
import { Outdated, Unreachable } from "@/panel/views/standing";

/**
 * To connect (docs/warm.md, §8): the user's own warm leads, those who answered their engagement
 * lately and are not connected yet, in the order a run checks them, a page at a time as the list
 * scrolls (@xsocial/ui's `usePages`), read again on each change. Each row opens the lead's profile
 * beside the panel, where the user connects: Xsocial never does. Opening a profile is a visit
 * (docs/visits.md), counted against the day's.
 *
 *   ◑ (JD) Jane Doe  CTO at Acme
 *   ◑ (OK) Omar Kamal  Head of Talent at Globex
 */
export function ToConnect() {
	const { gate, retry } = useGate();
	if (gate.state === "loading") return <RowsSkeleton />;
	if (gate.state === "failed") return <Unreachable error={gate.error} retry={retry} />;
	if (gate.state === "outdated") return <Outdated advice={gate.advice} retry={retry} />;
	return <LeadsToConnect />;
}

/** The warm leads, paged, once the app can be asked. */
function LeadsToConnect() {
	const host = usePanelHost();
	const [leadPages, loadNextPage] = usePages({
		load: async (from) => {
			const leadPage = await host.client().leadsToConnect(from);
			return { items: leadPage.leads, next: leadPage.next, total: leadPage.total };
		},
		key: "",
		id: (lead: Lead) => lead.id,
		onChange: host.onChanged,
		report: toast,
	});
	if (leadPages.state === "loading") return <RowsSkeleton />;
	if (leadPages.state === "failed") return <Unavailable what="your leads to connect with" />;
	if (leadPages.data.items.length === 0) return <NoneToConnect />;
	return (
		<div className="flex flex-col gap-2">
			<p className="px-1 text-body-sm text-mute">
				Warm: they answered you lately. Open their profile and connect.
			</p>
			<ul className="-mx-2 flex flex-col">
				{leadPages.data.items.map((lead) => (
					<LeadRow key={lead.id} lead={lead} />
				))}
			</ul>
			<More next={leadPages.data.next} onMore={loadNextPage}>
				<RowsSkeleton />
			</More>
		</div>
	);
}

/**
 * One lead: their stage's icon, picture, name and headline, opening their profile beside the
 * panel (the host's `open`).
 */
function LeadRow({ lead }: { lead: Lead }) {
	const host = usePanelHost();
	const leadName = lead.name ?? lead.linkedinUrl;
	return (
		<li>
			<button
				type="button"
				onClick={() => host.open(lead.linkedinUrl)}
				className="flex h-10 w-full cursor-pointer items-center gap-2 rounded-sm px-2 text-start hover:bg-hairline-soft/50"
			>
				<StageMark stage={lead.stage} />
				<Avatar label={leadName} url={lead.pictureUrl} size="sm" />
				<span dir="auto" className="shrink-0 truncate text-body-md text-ink">
					{leadName}
				</span>
				<Headline headline={lead.headline} />
			</button>
		</li>
	);
}

/** What they do, in grey after their name; nothing without it. */
function Headline({ headline }: { headline: string | null }) {
	if (headline === null) return null;
	return (
		<span dir="auto" className="min-w-0 truncate text-body-sm text-mute">
			{headline}
		</span>
	);
}

/** None of the user's leads is warm now. */
function NoneToConnect() {
	return (
		<Notice tone="info" title="No one to connect with yet">
			A lead turns warm once they answer your engagement: a reply, a reaction to your comment, a
			view of your profile. They show here then.
		</Notice>
	);
}

/** Three rows' shape while the leads load. */
function RowsSkeleton() {
	return (
		<div className="flex flex-col gap-3 py-1">
			<span className="sr-only">Loading your leads to connect with</span>
			<Skeleton className="h-6 w-full" />
			<Skeleton className="h-6 w-full" />
			<Skeleton className="h-6 w-full" />
		</div>
	);
}

/**
 * How many of the user's leads are warm, for the To connect tab's count: read at first and again
 * on each change; null while there are none, or the app can't be asked.
 */
export function useToConnectCount(): number | null {
	const host = usePanelHost();
	const [toConnectCount, setToConnectCount] = useState<number | null>(null);

	/** Asks the app how many there are, quiet (null) while it can't be asked. */
	const readCount = useCallback(async () => {
		const blocked = await host.blocked();
		if (blocked) return setToConnectCount(null);
		const firstPage = await safe(() => host.client().leadsToConnect(null));
		if (firstPage.errored()) return setToConnectCount(null);
		const total = firstPage.unwrap().total;
		if (total === 0) return setToConnectCount(null);
		setToConnectCount(total);
	}, [host]);

	useEffect(() => {
		void readCount();
		return host.onChanged(() => void readCount());
	}, [host, readCount]);
	return toConnectCount;
}
