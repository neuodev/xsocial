import { type Company, companyName } from "@xsocial/common";
import { Avatar, ago, Button, Clamped, IconButton, Skeleton, Spinner } from "@xsocial/ui";
import { ExternalLink, Link2, RefreshCw, Trash2 } from "lucide-react";
import { startTransition, useOptimistic, useState } from "react";

import { api, attempt } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { type Fact, factsOf, linkOf, siteOf } from "@/components/companies/facts";
import { CompanyLeads, LinkLeads } from "@/components/companies/leads";
import { BarActions } from "@/components/frame";
import type { Team } from "@/components/issues/people";
import { AssigneePicker } from "@/components/issues/pickers";
import { Card, Field, Sidebar, SidebarSkeleton } from "@/components/issues/sidebar";
import { LeadProfile } from "@/components/profile/profile";
import { TagsPicker } from "@/components/tagging/picker";
import { date } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { useDetail } from "@/hooks/frame";
import { useNow } from "@/hooks/now";

// A company's page, Linear's, as a project's is (issues/projects/page.tsx): a reading column of
// what it is, its logo, name, tagline, website and "About", then the leads who work there
// (leads.tsx); beside it, its sidebar's cards: Properties (who it is assigned to, picked in
// place, and when LinkedIn was last asked), and Details, what HarvestAPI told of it. Its name ends
// the panel's path, "Companies" going back to the list; at the bar's right, its LinkedIn page,
// looking it up again, deleting it, and "Link leads", the page's one primary action.
//
//   Leads › Companies › Neuodev                         ↗  ⟳  🗑  (🔗 Link leads)
//   ┌──────────────────────────────────────────┬───────────────────────────────┐
//   │  (N)                                     │ ┌ Properties ─────────────────┐ │
//   │  Neuodev                                 │ │ Assignee  (j) jane          │ │
//   │  Hiring, done well · neuodev.com         │ │ Looked up 2 hours ago       │ │
//   │                                          │ └─────────────────────────────┘ │
//   │  We build hiring tools for …             │ ┌ Details ────────────────────┐ │
//   │                                          │ │ Industry  Software           │ │
//   │  Leads 3                                 │ │ Size      11-50 · 12 on LI   │ │
//   │  (JD) Jane Doe  CTO at Neuodev       ⊘   │ └─────────────────────────────┘ │
//   └──────────────────────────────────────────┴───────────────────────────────┘
//
// A lead pressed opens their profile in the page's place, its name a step after the company's,
// which goes back to it.
export function CompanyPage({
	id,
	team,
	onBack,
}: {
	id: string;
	team: Team | null;
	// Back to the list of companies.
	onBack: () => void;
}) {
	const [company, reload] = useCommand(() => api.company(id), id);
	const [linking, setLinking] = useState(false);
	const [lead, setLead] = useState<string | null>(null);
	useDetail(titleOf(company), onBack);

	if (lead !== null) return <LeadProfile key={lead} leadId={lead} onBack={() => setLead(null)} />;
	return (
		<div className="flex h-full flex-col">
			<Body company={company} team={team} reload={reload} onOpenLead={setLead} />
			<Actions company={company} onRemoved={onBack} onLink={() => setLinking(true)} />
			<LinkLeads companyId={id} open={linking} onClose={() => setLinking(false)} />
		</div>
	);
}

// The path's last step: the company's name, once loaded.
function titleOf(company: Loaded<Company>): string | null {
	if (company.state !== "ready") return null;
	return companyName(company.data);
}

// What the page does, at the bar's right, once the company is loaded: its LinkedIn page, looking
// it up again, deleting it; then Link leads.
function Actions({
	company,
	onRemoved,
	onLink,
}: {
	company: Loaded<Company>;
	onRemoved: () => void;
	onLink: () => void;
}) {
	if (company.state !== "ready") return null;
	const { id, linkedinUrl } = company.data;
	return (
		<BarActions>
			<IconButton
				label="Open on LinkedIn"
				icon={<ExternalLink aria-hidden="true" className="size-4" />}
				onClick={() => attempt(() => api.openLinkedin(linkedinUrl))}
			/>
			<LookUp id={id} />
			<Remove id={id} onRemoved={onRemoved} />
			<Button variant="primary" icon={<Link2 aria-hidden="true" />} onClick={onLink}>
				Link leads
			</Button>
		</BarActions>
	);
}

// Asks HarvestAPI about the company again, now: for one whose look-up failed, or that changed on
// LinkedIn. It takes up to a minute, so a spinner shows in the button's place meanwhile; the page
// reloads with what it told, as the app says the company changed.
function LookUp({ id }: { id: string }) {
	const [asking, setAsking] = useState(false);
	async function lookUp() {
		setAsking(true);
		await attempt(() => api.lookUpCompany(id));
		setAsking(false);
	}
	if (asking) return <Spinner label="Looking it up on LinkedIn" />;
	return (
		<IconButton
			label="Look it up again"
			hint="Reads its LinkedIn page again, billed to your Apify account (about $0.004)."
			icon={<RefreshCw aria-hidden="true" className="size-4" />}
			onClick={lookUp}
		/>
	);
}

// Stops following the company, its leads staying leads, optimistically: back to the list at
// once, which loads again without it; a refusal toasts, and the list's reload shows it still
// there.
function Remove({ id, onRemoved }: { id: string; onRemoved: () => void }) {
	function remove() {
		onRemoved();
		attempt(() => api.removeCompany(id));
	}
	return (
		<IconButton
			label="Delete this company"
			hint="Its leads stay leads, no longer linked to it."
			icon={<Trash2 aria-hidden="true" className="size-4" />}
			onClick={remove}
		/>
	);
}

// The page's two columns once the company is loaded.
function Body({
	company,
	team,
	reload,
	onOpenLead,
}: {
	company: Loaded<Company>;
	team: Team | null;
	reload: () => Promise<void>;
	onOpenLead: (id: string) => void;
}) {
	if (company.state === "loading") return <Loading />;
	if (company.state === "failed") return <Unavailable what="this company" />;
	return (
		<div className="flex min-h-0 flex-1">
			<div className="min-w-0 flex-1 overflow-y-auto">
				<div className="mx-auto flex max-w-2xl flex-col gap-8 px-8 py-10">
					<Overview company={company.data} />
					<CompanyLeads companyId={company.data.id} onOpen={onOpenLead} />
				</div>
			</div>
			<Sidebar label="The company's properties">
				<Properties company={company.data} team={team} reload={reload} />
				<Details facts={factsOf(company.data)} />
			</Sidebar>
		</div>
	);
}

// What it is: its logo, name, tagline and website, then its "About", cut to six lines.
function Overview({ company }: { company: Company }) {
	const name = companyName(company);
	return (
		<section aria-label="About the company" className="flex flex-col gap-3">
			<Avatar label={name} url={company.logoUrl} size="lg" />
			<h1 dir="auto" className="text-heading-lg text-ink">
				{name}
			</h1>
			<Tagline company={company} />
			<About description={company.description} lookedUpAt={company.lookedUpAt} />
		</section>
	);
}

// Its tagline and website, in grey, those known.
function Tagline({ company }: { company: Company }) {
	if (company.tagline === null && company.website === null) return null;
	return (
		<p className="flex flex-wrap items-center gap-x-2 text-body-md text-mute">
			<Line text={company.tagline} />
			<Website website={company.website} />
		</p>
	);
}

function Line({ text }: { text: string | null }) {
	if (text === null) return null;
	return <span dir="auto">{text}</span>;
}

// Its website, opened in the browser.
function Website({ website }: { website: string | null }) {
	if (website === null) return null;
	return (
		<button
			type="button"
			onClick={() => attempt(() => api.openLink(linkOf(website)))}
			className="cursor-pointer text-link hover:underline"
		>
			{siteOf(website)}
		</button>
	);
}

// Its "About", cut to six lines; while HarvestAPI is still being asked, that it is.
function About({
	description,
	lookedUpAt,
}: {
	description: string | null;
	lookedUpAt: number | null;
}) {
	if (lookedUpAt === null) {
		return <p className="text-body-md text-faint">Looking it up on LinkedIn…</p>;
	}
	if (description === null) return null;
	return <Clamped text={description} lines={6} className="text-body-md text-body" />;
}

// Its properties: who it is assigned to and its tags, each picked in place, and when LinkedIn
// was last asked.
function Properties({
	company,
	team,
	reload,
}: {
	company: Company;
	team: Team | null;
	reload: () => Promise<void>;
}) {
	return (
		<Card title="Properties">
			<Field name="Assignee">
				<Assignee company={company} team={team} reload={reload} />
			</Field>
			<Field name="Tags">
				<TagsPicker subject="company" id={company.id} tagIds={company.tagIds} reload={reload} />
			</Field>
			<Field name="Looked up">
				<LookedUp at={company.lookedUpAt} />
			</Field>
		</Card>
	);
}

// Who it is assigned to, changed optimistically: the pick shows at once, the change is sent, and
// it holds until the page loads again with it; a refusal toasts, and the reload puts the last
// assignee back.
function Assignee({
	company,
	team,
	reload,
}: {
	company: Company;
	team: Team | null;
	reload: () => Promise<void>;
}) {
	const [assigneeId, setShown] = useOptimistic(company.assigneeId);
	function assign(next: string | null) {
		startTransition(async () => {
			setShown(next);
			await attempt(() => api.assignCompany({ id: company.id, assigneeId: next }));
			await reload();
		});
	}
	// The members to pick from, and who is asking; none until the team loads.
	const members = team === null ? [] : team.members;
	const me = team === null ? null : team.me;
	return (
		<AssigneePicker
			assigneeId={assigneeId}
			members={members}
			me={me}
			onChange={assign}
			look="row"
		/>
	);
}

// When LinkedIn was last asked about it, "2 hours ago", its day on hover; "Not yet" while it is
// being asked.
function LookedUp({ at }: { at: number | null }) {
	if (at === null) return <span className="px-2 text-body-sm text-faint">Not yet</span>;
	return <Ago at={at} />;
}

// A moment as "2 hours ago", kept current each minute.
function Ago({ at }: { at: number }) {
	const now = useNow(MINUTE_MS);
	return (
		<time
			dateTime={new Date(at).toISOString()}
			title={date(at)}
			className="px-2 text-body-sm text-body"
		>
			{ago(at, now)}
		</time>
	);
}

const MINUTE_MS = 60_000;

// What HarvestAPI told of it (facts.ts, `factsOf`), each a field; nothing while it is unknown.
function Details({ facts }: { facts: Fact[] }) {
	if (facts.length === 0) return null;
	return (
		<Card title="Details">
			{facts.map((fact) => (
				<FactField key={fact.name} fact={fact} />
			))}
		</Card>
	);
}

function FactField({ fact }: { fact: Fact }) {
	return (
		<Field name={fact.name} align="top">
			<span dir="auto" className="px-2 py-1.5 text-body-sm text-body">
				{fact.value}
			</span>
		</Field>
	);
}

// The page's shape while it loads: the reading column's logo, name and lines, and the sidebar.
function Loading() {
	return (
		<div className="flex min-h-0 flex-1">
			<span className="sr-only">Loading the company</span>
			<div className="mx-auto flex w-full max-w-2xl flex-col gap-3 px-8 py-10">
				<Skeleton className="size-12 rounded-full" />
				<Skeleton className="h-6 w-48" />
				<Skeleton className="h-4 w-72" />
				<Skeleton className="h-4 w-full" />
			</div>
			<SidebarSkeleton />
		</div>
	);
}
