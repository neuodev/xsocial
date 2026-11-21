import {
	type Company,
	type CompanyLeads,
	companyName,
	type Lead,
	type LeadId,
	safe,
} from "@xsocial/common";
import { Avatar, Button, IconButton, Skeleton, toast } from "@xsocial/ui";
import { Plus, Unlink } from "lucide-react";
import { startTransition, useCallback, useEffect, useOptimistic, useState } from "react";

import { type Blocked, type PanelHost, usePanelHost } from "@/panel/views/host";
import { Outdated, Unreachable } from "@/panel/views/standing";

/**
 * How long the panel waits between asking again about a company still being looked up on
 * LinkedIn, in milliseconds, and how many times it asks: every 5 seconds for 2 minutes, a
 * look-up taking under one.
 */
const RECHECK_MS = 5_000;
const RECHECKS = 24;

/**
 * Where the company of the tab's page stands with the app, on its page or any of its subpages
 * (its people, its posts): followed, its logo, name, tagline and size, and the leads who work
 * there, each opening their profile in the tab; or not yet, with Follow company.
 *
 *   (N) Neuodev                                     ╭ (N) acme ─────────────────╮
 *       Hiring, done well                           │ Not followed yet          │
 *       Software · 11-50 · 3 leads                  │ (+ Follow company)        │
 *   Leads                                           ╰───────────────────────────╯
 *   (JD) Jane Doe   CTO                     ⊘
 *
 * A company just followed is looked up on LinkedIn behind it: "Looking it up on LinkedIn…"
 * shows, and the panel asks again every few seconds until its details are in.
 */
export function CompanyView({ page }: { page: string }) {
	const company = useCompany(page);
	const found = company.found;
	if (found.state === "loading") return <Loading />;
	if (found.state === "failed") return <Unreachable error={found.error} retry={company.retry} />;
	if (found.state === "outdated") {
		return <Outdated advice={found.advice} retry={company.retry} />;
	}
	if (found.state === "missing" || found.state === "following") {
		return (
			<NotFollowed page={page} following={found.state === "following"} follow={company.follow} />
		);
	}
	return (
		<div className="flex flex-col gap-4">
			<CompanyCard company={found.company} />
			<Leads key={found.company.id} company={found.company} />
		</div>
	);
}

/**
 * Where the company stands:
 *
 * | state       | meaning                                       | panel shows             |
 * | ----------- | --------------------------------------------- | ----------------------- |
 * | `loading`   | asking the app                                | a skeleton of the card  |
 * | `found`     | followed                                      | it, and its leads       |
 * | `missing`   | not followed                                  | Follow company          |
 * | `following` | being followed                                | the same, button busy   |
 * | `failed`    | the app could not be reached, or it refused   | the reason, "Try again" |
 * | `outdated`  | this extension is not the app's version       | how to update it        |
 */
type Found =
	| { state: "loading" }
	| {
			state: "found";
			/** The company, as the app has it. */
			company: Company;
	  }
	| { state: "missing" }
	| { state: "following" }
	| Blocked;

/** The company at `page`, once the app has confirmed it works with this extension's version. */
async function findAt(host: PanelHost, page: string): Promise<Found> {
	const stop = await host.blocked();
	if (stop) return stop;
	const answer = await safe(host.client().findCompany(page));
	if (answer.errored()) return { state: "failed", error: answer.error().message };
	const company = answer.unwrap();
	if (company === null) return { state: "missing" };
	return { state: "found", company };
}

/** The company found at a page, and what the panel can do with it (`useCompany`). */
type Followed = {
	/** Where the company stands with the app. */
	found: Found;
	/** Follows it, the button busy meanwhile. */
	follow: () => Promise<void>;
	/** Asks the app again, from the skeleton. */
	retry: () => Promise<void>;
};

/**
 * Finds the company on mount and on `retry`; `follow` follows it; while it is still being
 * looked up on LinkedIn, asks again every `RECHECK_MS`, at most `RECHECKS` times.
 */
function useCompany(page: string): Followed {
	const host = usePanelHost();
	const [found, setFound] = useState<Found>({ state: "loading" });

	/** Shows the skeleton, then where the company stands. */
	const find = useCallback(async () => {
		setFound({ state: "loading" });
		setFound(await findAt(host, page));
	}, [host, page]);

	/** Follows the company; refused, the card says why, with "Try again". */
	const follow = useCallback(async () => {
		setFound({ state: "following" });
		const answer = await safe(host.client().followCompany(page));
		if (answer.errored()) return setFound({ state: "failed", error: answer.error().message });
		setFound({ state: "found", company: answer.unwrap().company });
	}, [host, page]);

	useEffect(() => {
		void find();
	}, [find]);

	/** While the company shown is still being looked up, ask again until its details are in. */
	const waiting = found.state === "found" && found.company.lookedUpAt === null;
	useEffect(() => {
		if (!waiting) return;
		let asked = 0;
		const timer = setInterval(() => {
			asked += 1;
			if (asked > RECHECKS) return clearInterval(timer);
			void findAt(host, page).then(setFound);
		}, RECHECK_MS);
		return () => clearInterval(timer);
	}, [host, waiting, page]);

	return { found, follow, retry: find };
}

/**
 * The company: its logo and name, its tagline, and its industry, size and how many leads work
 * there, those known; while LinkedIn is still being asked, that it is.
 */
function CompanyCard({ company }: { company: Company }) {
	const name = companyName(company);
	return (
		<div className="flex items-center gap-3 rounded-md border border-hairline bg-canvas-elevated p-4">
			<Avatar label={name} url={company.logoUrl} size="lg" shape="square" />
			<div className="min-w-0">
				<p dir="auto" className="truncate text-label-sm text-ink">
					{name}
				</p>
				<Tagline company={company} />
				<p className="text-body-sm text-mute">{factsLine(company)}</p>
			</div>
		</div>
	);
}

/** Its tagline; while LinkedIn is still being asked, that it is; nothing without one. */
function Tagline({ company }: { company: Company }) {
	if (company.lookedUpAt === null) {
		return <p className="text-body-sm text-faint">Looking it up on LinkedIn…</p>;
	}
	if (company.tagline === null) return null;
	return (
		<p dir="auto" className="truncate text-body-sm text-body">
			{company.tagline}
		</p>
	);
}

/**
 * Its first industry, its declared size and its leads, those known, as one line.
 *
 *   Software, "11-50", 3 → "Software · 11-50 · 3 leads"; nothing known, 0 → "No leads yet"
 */
export function factsLine(company: Company): string {
	const industry = company.industries.at(0);
	const parts = [industry, company.employeeRange, leadsText(company.leadCount)];
	return parts.filter((part) => part !== undefined && part !== null).join(" · ");
}

/** "No leads yet", "1 lead", "3 leads". */
function leadsText(count: number): string {
	if (count === 0) return "No leads yet";
	if (count === 1) return "1 lead";
	return `${count} leads`;
}

/**
 * The company's leads, a page at a time ("More" for the next), each opening their profile in the
 * tab; on hover, unlinking them, optimistically: gone at once, read again once done; a refusal
 * toasts, and the reload shows them back.
 */
function Leads({ company }: { company: Company }) {
	const host = usePanelHost();
	const [pages, setPages] = useState<CompanyLeads | null>(null);
	const [unlinked, hide] = useOptimistic<LeadId[], LeadId>([], (now, id) => [...now, id]);

	/** The first page; with `from`, the page after it, appended. */
	const load = useCallback(
		async (from: LeadId | null) => {
			const answer = await safe(host.client().companyLeads(company.id, from));
			if (answer.errored()) return toast(answer.error().message);
			const page = answer.unwrap();
			setPages((before) => appended(before, page, from));
		},
		[host, company.id],
	);

	useEffect(() => {
		void load(null);
	}, [load]);

	/** Hides the lead at once, unlinks them, then reads the first page again. */
	function unlink(lead: Lead) {
		startTransition(async () => {
			hide(lead.id);
			const answer = await safe(host.client().unlinkLeads(company.id, [lead.id]));
			if (answer.errored()) toast(answer.error().message);
			await load(null);
		});
	}

	if (pages === null) return <Skeleton className="h-10 w-full" label="Loading its leads" />;
	const shown = pages.leads.filter((lead) => !unlinked.includes(lead.id));
	return (
		<section aria-label="Its leads" className="flex flex-col gap-1">
			<h2 className="text-label-sm text-ink">Leads</h2>
			<LeadRows shown={shown} onUnlink={unlink} />
			<MoreLeads next={pages.next} onMore={(from) => void load(from)} />
		</section>
	);
}

/**
 * A page added to those read: the first page in their place, a later one after them.
 *
 *   before [a, b], page [c], from b's next → [a, b, c]; from null → [c]
 */
function appended(
	before: CompanyLeads | null,
	page: CompanyLeads,
	from: LeadId | null,
): CompanyLeads {
	if (from === null || before === null) return page;
	return { ...page, leads: [...before.leads, ...page.leads] };
}

/** The leads shown, or what a company with none says. */
function LeadRows({ shown, onUnlink }: { shown: Lead[]; onUnlink: (lead: Lead) => void }) {
	if (shown.length === 0) {
		return (
			<p className="text-body-sm text-mute">
				No leads linked yet. Open a person's profile to link them to this company.
			</p>
		);
	}
	return (
		<ul className="-mx-2 flex flex-col">
			{shown.map((lead) => (
				<LeadRow key={lead.id} lead={lead} onUnlink={onUnlink} />
			))}
		</ul>
	);
}

/**
 * One lead: their picture, name and headline, opening their profile beside the panel (the host's
 * `open`); unlinking them on hover.
 */
function LeadRow({ lead, onUnlink }: { lead: Lead; onUnlink: (lead: Lead) => void }) {
	const host = usePanelHost();
	const name = lead.name ?? lead.linkedinUrl;
	return (
		<li className="group flex h-10 items-center gap-2 rounded-sm px-2 hover:bg-hairline-soft/50">
			<button
				type="button"
				onClick={() => host.open(lead.linkedinUrl)}
				className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-start"
			>
				<Avatar label={name} url={lead.pictureUrl} size="sm" />
				<span dir="auto" className="shrink-0 truncate text-body-md text-ink">
					{name}
				</span>
				<Headline headline={lead.headline} />
			</button>
			<IconButton
				label={`Unlink ${name}`}
				hint="They stay a lead."
				size="sm"
				icon={<Unlink aria-hidden="true" className="size-4" />}
				onClick={() => onUnlink(lead)}
				className="opacity-0 transition-opacity focus-visible:opacity-100 group-hover:opacity-100"
			/>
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

/** "More", reading the next page; nothing after the last. */
function MoreLeads({ next, onMore }: { next: LeadId | null; onMore: (from: LeadId) => void }) {
	if (next === null) return null;
	return (
		<Button variant="ghost" onClick={() => onMore(next)} className="self-start">
			More
		</Button>
	);
}

/**
 * The page's company slug, as the card names it until it is followed:
 * "https://www.linkedin.com/company/neuodev" → "neuodev"; the page itself without one.
 */
function slugOf(page: string): string {
	const slug = page.split("/").at(-1);
	if (slug === undefined || slug === "") return page;
	return slug;
}

/** The company not followed: its page's slug, and Follow company, busy while following. */
function NotFollowed({
	page,
	following,
	follow,
}: {
	/** The company's page: "https://www.linkedin.com/company/neuodev". */
	page: string;
	/** Whether it is being followed now. */
	following: boolean;
	/** Follows it. */
	follow: () => void;
}) {
	const slug = slugOf(page);
	return (
		<div className="flex flex-col gap-4 rounded-md border border-hairline bg-canvas-elevated p-4">
			<div className="flex items-center gap-3">
				<Avatar label={slug} url={null} size="lg" />
				<div className="min-w-0">
					<p className="truncate text-label-sm text-ink">{slug}</p>
					<p className="text-body-sm text-mute">Not followed yet</p>
				</div>
			</div>
			<Button
				variant="primary"
				icon={<Plus aria-hidden="true" />}
				busy={following}
				onClick={follow}
				className="self-start"
			>
				Follow company
			</Button>
		</div>
	);
}

/** The card's shape while the app answers. */
function Loading() {
	return (
		<div className="rounded-md border border-hairline bg-canvas-elevated p-4">
			<div className="flex items-center gap-3">
				<Skeleton className="size-12 rounded-full" label="Looking up this company" />
				<div className="flex flex-1 flex-col gap-2">
					<Skeleton className="h-5 w-32" />
					<Skeleton className="h-4 w-24" />
				</div>
			</div>
		</div>
	);
}
