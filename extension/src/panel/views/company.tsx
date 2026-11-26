import {
	type Company,
	type CompanyLeads,
	companyName,
	type Lead,
	type LeadId,
	safe,
} from "@xsocial/common";
import { Avatar, Button, IconButton, Skeleton, StageMark, toast } from "@xsocial/ui";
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
const RECHECK_COUNT = 24;

/**
 * Where the company of the tab's page stands with the app, on its page or any of its subpages
 * (its people, its posts): followed, its logo, name, tagline and size, and the leads who work
 * there, each with their stage's icon and opening their profile in the tab; or not yet, with
 * Follow company.
 *
 *   (N) Neuodev                                     ╭ (N) acme ─────────────────╮
 *       Hiring, done well                           │ Not followed yet          │
 *       Software · 11-50 · 3 leads                  │ (+ Follow company)        │
 *   Leads                                           ╰───────────────────────────╯
 *   ◑ (JD) Jane Doe   CTO                    ⊘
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

/** Finds the company at `page`, once the app has confirmed it works with this extension. */
async function findCompanyAt(host: PanelHost, page: string): Promise<Found> {
	const blockedState = await host.blocked();
	if (blockedState) return blockedState;
	const companyAnswer = await safe(host.client().findCompany(page));
	if (companyAnswer.errored()) return { state: "failed", error: companyAnswer.error().message };
	const company = companyAnswer.unwrap();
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
 * looked up on LinkedIn, asks again every `RECHECK_MS`, at most `RECHECK_COUNT` times.
 */
function useCompany(page: string): Followed {
	const host = usePanelHost();
	const [found, setFound] = useState<Found>({ state: "loading" });

	/** Shows the skeleton, then where the company stands. */
	const findCompany = useCallback(async () => {
		setFound({ state: "loading" });
		setFound(await findCompanyAt(host, page));
	}, [host, page]);

	/** Follows the company; refused, the card says why, with "Try again". */
	const followCompany = useCallback(async () => {
		setFound({ state: "following" });
		const followAnswer = await safe(host.client().followCompany(page));
		if (followAnswer.errored()) {
			return setFound({ state: "failed", error: followAnswer.error().message });
		}
		setFound({ state: "found", company: followAnswer.unwrap().company });
	}, [host, page]);

	useEffect(() => {
		void findCompany();
	}, [findCompany]);

	/** While the company shown is still being looked up, ask again until its details are in. */
	const isLookingUp = found.state === "found" && found.company.lookedUpAt === null;
	useEffect(() => {
		if (!isLookingUp) return;
		let askedCount = 0;
		const recheckTimer = setInterval(() => {
			askedCount += 1;
			if (askedCount > RECHECK_COUNT) return clearInterval(recheckTimer);
			void findCompanyAt(host, page).then(setFound);
		}, RECHECK_MS);
		return () => clearInterval(recheckTimer);
	}, [host, isLookingUp, page]);

	return { found, follow: followCompany, retry: findCompany };
}

/**
 * The company: its logo and name, its tagline, and its industry, size and how many leads work
 * there, those known; while LinkedIn is still being asked, that it is.
 */
function CompanyCard({ company }: { company: Company }) {
	const companyLabel = companyName(company);
	return (
		<div className="flex items-center gap-3 rounded-md border border-hairline bg-canvas-elevated p-4">
			<Avatar label={companyLabel} url={company.logoUrl} size="lg" shape="square" />
			<div className="min-w-0">
				<p dir="auto" className="truncate text-label-sm text-ink">
					{companyLabel}
				</p>
				<Tagline company={company} />
				<p className="text-body-sm text-mute">{writeFactsLine(company)}</p>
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
 * Writes its first industry, its declared size and its leads, those known, as one line.
 *
 *   Software, "11-50", 3 → "Software · 11-50 · 3 leads"; nothing known, 0 → "No leads yet"
 */
export function writeFactsLine(company: Company): string {
	const firstIndustry = company.industries.at(0);
	const factParts = [firstIndustry, company.employeeRange, writeLeadCount(company.leadCount)];
	return factParts.filter((part) => part !== undefined && part !== null).join(" · ");
}

/** Writes how many leads work there: "No leads yet", "1 lead", "3 leads". */
function writeLeadCount(leadCount: number): string {
	if (leadCount === 0) return "No leads yet";
	if (leadCount === 1) return "1 lead";
	return `${leadCount} leads`;
}

/**
 * The company's leads, a page at a time ("More" for the next), each opening their profile in the
 * tab; on hover, unlinking them, optimistically: gone at once, read again once done; a refusal
 * toasts, and the reload shows them back.
 */
function Leads({ company }: { company: Company }) {
	const host = usePanelHost();
	const [leadPages, setLeadPages] = useState<CompanyLeads | null>(null);
	const [unlinkedIds, hideLead] = useOptimistic<LeadId[], LeadId>([], (hiddenIds, leadId) => [
		...hiddenIds,
		leadId,
	]);

	/** Loads the first page; with `from`, the page after it, appended. */
	const loadLeadPage = useCallback(
		async (from: LeadId | null) => {
			const pageAnswer = await safe(host.client().companyLeads(company.id, from));
			if (pageAnswer.errored()) return toast(pageAnswer.error().message);
			const leadPage = pageAnswer.unwrap();
			setLeadPages((pagesBefore) => appendLeadPage({ pagesBefore, leadPage, from }));
		},
		[host, company.id],
	);

	useEffect(() => {
		void loadLeadPage(null);
	}, [loadLeadPage]);

	/** Hides the lead at once, unlinks them, then reads the first page again. */
	function unlinkLead(lead: Lead) {
		startTransition(async () => {
			hideLead(lead.id);
			const unlinkAnswer = await safe(host.client().unlinkLeads(company.id, [lead.id]));
			if (unlinkAnswer.errored()) toast(unlinkAnswer.error().message);
			await loadLeadPage(null);
		});
	}

	if (leadPages === null) return <Skeleton className="h-10 w-full" label="Loading its leads" />;
	const shownLeads = leadPages.leads.filter((lead) => !unlinkedIds.includes(lead.id));
	return (
		<section aria-label="Its leads" className="flex flex-col gap-1">
			<h2 className="text-label-sm text-ink">Leads</h2>
			<LeadRows shown={shownLeads} onUnlink={unlinkLead} />
			<MoreLeads next={leadPages.next} onMore={(from) => void loadLeadPage(from)} />
		</section>
	);
}

/**
 * Appends a page to those read: the first page in their place, a later one after them.
 *
 *   pagesBefore [a, b], leadPage [c], from b's next → [a, b, c]; from null → [c]
 */
function appendLeadPage({
	pagesBefore,
	leadPage,
	from,
}: {
	pagesBefore: CompanyLeads | null;
	leadPage: CompanyLeads;
	from: LeadId | null;
}): CompanyLeads {
	if (from === null || pagesBefore === null) return leadPage;
	return { ...leadPage, leads: [...pagesBefore.leads, ...leadPage.leads] };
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
 * One lead: their stage's icon (docs/warm.md, @xsocial/ui's `StageMark`), as Linear puts a
 * status before its title; their picture, name and headline, opening their profile beside the
 * panel (the host's `open`); unlinking them on hover.
 */
function LeadRow({ lead, onUnlink }: { lead: Lead; onUnlink: (lead: Lead) => void }) {
	const host = usePanelHost();
	const leadName = lead.name ?? lead.linkedinUrl;
	return (
		<li className="group flex h-10 items-center gap-2 rounded-sm px-2 hover:bg-hairline-soft/50">
			<button
				type="button"
				onClick={() => host.open(lead.linkedinUrl)}
				className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-start"
			>
				<StageMark stage={lead.stage} />
				<Avatar label={leadName} url={lead.pictureUrl} size="sm" />
				<span dir="auto" className="shrink-0 truncate text-body-md text-ink">
					{leadName}
				</span>
				<Headline headline={lead.headline} />
			</button>
			<IconButton
				label={`Unlink ${leadName}`}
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
 * Reads the page's company slug, as the card names it until it is followed:
 * "https://www.linkedin.com/company/neuodev" → "neuodev"; the page itself without one.
 */
function readCompanySlug(page: string): string {
	const companySlug = page.split("/").at(-1);
	if (companySlug === undefined || companySlug === "") return page;
	return companySlug;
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
	const companySlug = readCompanySlug(page);
	return (
		<div className="flex flex-col gap-4 rounded-md border border-hairline bg-canvas-elevated p-4">
			<div className="flex items-center gap-3">
				<Avatar label={companySlug} url={null} size="lg" />
				<div className="min-w-0">
					<p className="truncate text-label-sm text-ink">{companySlug}</p>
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
