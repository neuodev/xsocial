import type { LeadId } from "@xsocial/common";
import {
	Avatar,
	Button,
	Flow,
	type FlowLink,
	type FlowNode,
	LinkedinIcon,
	quoteSource,
	Skeleton,
} from "@xsocial/ui";
import { Archive, ArchiveRestore } from "lucide-react";
import type { ReactNode } from "react";

import { api, type Lead, type Profile, type Standing, toastFailure } from "@/api";
import type { Topic } from "@/changes";
import { Notes, Section } from "@/components/analytics/section";
import { Unavailable } from "@/components/common/unavailable";
import { Employers } from "@/components/companies/employers";
import { LeadNotes } from "@/components/leads/notes";
import { Weight, Year } from "@/components/profile/activity";
import { flowOf } from "@/components/profile/paths";
import {
	activitiesText,
	answeredText,
	archivedText,
	costText,
	placeText,
	removedText,
	standingDetail,
	standingName,
	when,
} from "@/components/profile/sentences";
import { Timeline } from "@/components/profile/timeline";
import { TagsPicker } from "@/components/tagging/picker";
import { bareUrl, date, leadLabel } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { useDetail } from "@/hooks/frame";
import { useSaved } from "@/hooks/optimistic/saved";

/**
 * What a lead's profile (`api.leadProfile`) holds, as topics: the lead and its tags ("leads");
 * its standing in the order a run checks leads, which the tags' ranks ("tags"), its posts'
 * importance ("activities", "proposals") and its checks ("runs") decide; its costs ("runs"); and
 * its activities summed up, with what was scheduled, done and answered on them ("schedules",
 * "engagements"). Its companies are `Employers`' own load, so not "companies".
 */
const PROFILE_TOPICS: readonly Topic[] = [
	"leads",
	"tags",
	"activities",
	"proposals",
	"schedules",
	"engagements",
	"runs",
];

/**
 * A lead's profile page, opened from the Leads screen (src-tauri/src/profile.rs), as Linear lays
 * out an issue: the main column, who they are, then their year, how important their activities
 * are, how they went, and each activity, as open sections under hairlines; beside it, a panel of
 * their properties: where they stand in the order a run checks leads, when they were checked and
 * last active, their tags and companies, added, their LinkedIn, and your notes on engaging with
 * them. Read again whenever the app says something changed.
 *
 *   (picture) Jane Doe                                   │ Where they stand (i)
 *   Senior Recruiter at Fawry · Cairo, Egypt             │ Active · high importance
 *   ──────────────────────────────────────────────────── │ Place      2nd of 1,332
 *   Their year (i)                                       │ Checked    Oct 20, 1:00 PM
 *   [calendar]                                           │ Active     Oct 19, 9:12 AM
 *   ──────────────────────────────────────────────────── │ Tags       🏷 Decision maker
 *                                                        │ Companies  🏢 Neuodev
 *                                                        │ Added      Oct 10, 2026
 *   How important their activities are · How their       │ LinkedIn   linkedin.com/in/jane
 *   activities went · Activities                         │ Notes …
 *
 * The panel's bar names the lead after the screen: "Leads › Jane Doe", "Leads" going back.
 */
export function LeadProfile({ leadId, onBack }: { leadId: LeadId; onBack: () => void }) {
	const [profile, reload] = useCommand(() => api.leadProfile(leadId), leadId, {
		topics: PROFILE_TOPICS,
	});
	useDetail(titleOf(profile), onBack);
	return <Body profile={profile} reload={reload} />;
}

/** The page's title: the lead's name once loaded; "Lead" meanwhile, and when it failed. */
function titleOf(profile: Loaded<Profile>): string {
	if (profile.state !== "ready") return "Lead";
	return leadLabel(profile.data.lead);
}

/** The page: its skeleton while the profile loads, why not when it failed, else the profile. */
function Body({
	profile,
	reload,
}: {
	/** The lead's profile, as loaded. */
	profile: Loaded<Profile>;
	/** Reads the profile again, settling once it has: what a change on it holds out for. */
	reload: () => Promise<void>;
}) {
	if (profile.state === "loading") return <ProfileSkeleton />;
	if (profile.state === "failed") {
		return (
			<div className="mx-auto max-w-3xl px-8 py-8">
				<Unavailable what="this lead" />
			</div>
		);
	}
	return (
		<div
			className="flex min-h-full"
			{...quoteSource({
				title: leadLabel(profile.data.lead),
				kind: "lead",
				id: profile.data.lead.id,
			})}
		>
			<div className="min-w-0 flex-1">
				<div className="mx-auto max-w-3xl px-8 pt-8">
					<Who lead={profile.data.lead} />
					<Year calendar={profile.data.calendar} />
					<Weight importance={profile.data.importance} />
					<Together profile={profile.data} />
					<Timeline leadId={profile.data.lead.id} />
				</div>
			</div>
			<Properties lead={profile.data.lead} standing={profile.data.standing} reload={reload} />
		</div>
	);
}

/**
 * Their picture and name, as the page's title, then what they do and where.
 *
 *   (picture) Jane Doe
 *             Senior Recruiter at Fawry · Cairo, Egypt
 */
function Who({ lead }: { lead: Lead }) {
	const name = leadLabel(lead);
	return (
		<header className="flex items-center gap-4 pb-8">
			<Avatar label={name} url={lead.pictureUrl} size="lg" />
			<div className="min-w-0">
				<h1 dir="auto" className="text-heading-lg text-ink">
					{name}
				</h1>
				<About lead={lead} />
			</div>
		</header>
	);
}

/**
 * "Senior Recruiter at Fawry · Cairo, Egypt", as the page they were added from showed it;
 * nothing without either, their LinkedIn being in the properties.
 */
function About({ lead }: { lead: Lead }) {
	const known = [lead.headline, lead.location].filter((part) => part !== null);
	if (known.length === 0) return null;
	return (
		<p dir="auto" className="mt-1 text-body-md text-mute">
			{known.join(" · ")}
		</p>
	);
}

/**
 * The properties' rows: a name in a column of its own (5rem), the value in the rest, which a long
 * one (an address) truncates in rather than spilling past the panel.
 */
const FACTS = "grid grid-cols-[5rem_minmax(0,1fr)] gap-x-3 gap-y-2 text-body-sm";

/**
 * The panel of their properties, Linear's issue sidebar: its hairline down the page's whole
 * height, its contents pinned at the top as the page scrolls. Their tags and the companies they
 * work at are picked in place (tagging/picker.tsx, companies/employers.tsx).
 */
function Properties({
	lead,
	standing,
	reload,
}: {
	/** The lead the page is about. */
	lead: Lead;
	/** Where they stand in the order a run checks leads; null for a lead not in it. */
	standing: Standing | null;
	/** Reads the profile again, settling once it has. */
	reload: () => Promise<void>;
}) {
	return (
		<aside className="w-80 shrink-0 border-hairline border-s">
			<div className="sticky top-0 flex flex-col gap-6 px-6 py-8">
				<WhereTheyStand standing={standing} lead={lead} />
				<Shelve lead={lead} reload={reload} />
				<dl className={FACTS}>
					<Property label="Tags">
						<TagsPicker
							tagged={{ subject: "lead", id: lead.id }}
							tagIds={lead.tagIds}
							reload={reload}
						/>
					</Property>
					<Property label="Companies">
						<Employers leadId={lead.id} />
					</Property>
					<Property label="Added">{date(lead.createdAt)}</Property>
					<Property label="LinkedIn">
						<button
							type="button"
							onClick={() => toastFailure(api.openLinkedin(lead.linkedinUrl))}
							className="flex max-w-full cursor-pointer items-center gap-1.5 text-start text-ink hover:text-link"
						>
							<LinkedinIcon className="size-3.5 shrink-0" />
							<span className="min-w-0 truncate">{bareUrl(lead.linkedinUrl)}</span>
						</button>
					</Property>
				</dl>
				<section className="border-hairline border-t pt-6">
					<LeadNotes lead={lead} />
				</section>
			</div>
		</aside>
	);
}

/**
 * Where they stand in the order a run checks leads: their tier and importance, their place in
 * the next run, what that means, and when their posts were last checked and they were last
 * active; for a lead off the list (removed or archived), that no run checks them.
 *
 *   Where they stand (i)
 *   Active · high importance
 *   Posted in the last 14 days, with a post of high importance in the last 60 days.
 *   Place     2nd of 1,332 leads in the next run
 *   Checked   Oct 20, 2026, 1:00 PM
 *   Active    Oct 19, 2026, 9:12 AM
 */
function WhereTheyStand({ standing, lead }: { standing: Standing | null; lead: Lead }) {
	return (
		<section className="flex flex-col gap-3">
			<div className="flex items-center gap-1.5">
				<h2 className="text-label-sm text-ink">Where they stand</h2>
				<Notes notes={STANDING_NOTES} />
			</div>
			<StandingFacts standing={standing} lead={lead} />
		</section>
	);
}

/**
 * Archives the lead, out of runs and the review (Unarchive, once archived, puts them back); a
 * quiet ghost button under where they stand, as it is no page's main action. Nothing for a lead
 * removed from the list, which only adding again brings back.
 *
 * Optimistic (hooks/optimistic/saved.ts): the button turns into the other at once, held until the
 * page reads itself again (`reload`); a refusal toasts, and the reload turns it back.
 *
 *   (🗄 Archive)          (🗄↑ Unarchive)
 */
function Shelve({ lead, reload }: { lead: Lead; reload: () => Promise<void> }) {
	const [archived, shelve] = useSaved({
		saved: lead.archivedAt !== null,
		save: (archive) => shelveCommand(archive)([lead.id]),
		reload,
	});
	if (lead.removedAt !== null) return null;
	return (
		<Button
			variant="ghost"
			icon={<ShelveIcon archived={archived} />}
			onClick={() => shelve(!archived)}
			className="self-start"
		>
			{shelveLabel(archived)}
		</Button>
	);
}

/** What archiving (`archive`) or unarchiving a lead asks the app. */
function shelveCommand(archive: boolean): (ids: LeadId[]) => Promise<number> {
	if (archive) return api.archiveLeads;
	return api.unarchiveLeads;
}

/** Shelve's label: "Unarchive" for an archived lead, "Archive" for one on the list. */
function shelveLabel(archived: boolean): string {
	if (archived) return "Unarchive";
	return "Archive";
}

/** Shelve's icon: the box with its arrow up for an archived lead, the box for one on the list. */
function ShelveIcon({ archived }: { archived: boolean }) {
	if (archived) return <ArchiveRestore aria-hidden="true" />;
	return <Archive aria-hidden="true" />;
}

/** What Where they stand's (i) says: the order runs check leads in, and what the place means. */
const STANDING_NOTES = [
	"Runs check your leads in this order: fresh ones first, then active, quiet and dormant ones. Within a tier, the leads checked longest ago go first, then those with more activities of high and medium importance, then those with your priority tags.",
	"The place is where they would be if a run started now. A run stops once its budget per run is spent, so a lead far down the list may wait for a later run.",
];

/**
 * What Where they stand says: that a removed or archived lead is out of runs, in that order (a
 * removed lead may have been archived first); that one not yet in the order will be; else their
 * tier, band, place and times.
 */
function StandingFacts({ standing, lead }: { standing: Standing | null; lead: Lead }) {
	if (standing === null && lead.removedAt !== null) {
		return <p className="text-body-sm text-mute">{removedText(lead.removedAt)}</p>;
	}
	if (standing === null && lead.archivedAt !== null) {
		return <p className="text-body-sm text-mute">{archivedText(lead.archivedAt)}</p>;
	}
	if (standing === null) {
		return (
			<p className="text-body-sm text-mute">Not in the order yet: the next run reads it afresh.</p>
		);
	}
	return (
		<>
			<div>
				<p className="text-body-md text-ink">{standingName(standing)}</p>
				<p className="text-body-sm text-mute">{standingDetail(standing)}</p>
			</div>
			<dl className={FACTS}>
				<Property label="Place">{placeText(standing)}</Property>
				<Property label="Checked">{when(standing.checkedAt, "Never yet")}</Property>
				<Property label="Active">{when(standing.postedAt, "Nothing collected")}</Property>
			</dl>
		</>
	);
}

/** One property: its name in grey, its value beside it. */
function Property({ label, children }: { label: string; children: ReactNode }) {
	return (
		<>
			<dt className="text-mute">{label}</dt>
			<dd className="min-w-0 text-ink">{children}</dd>
		</>
	);
}

/**
 * How their activities went, as a flow from how important each was, to your engagement with it,
 * to their response to it (paths.ts), with how they responded and what checking them cost in a
 * sentence over it. Pointing at a block or a band says how many went that way.
 */
function Together({ profile }: { profile: Profile }) {
	const flow = flowOf(profile.paths);
	return (
		<Section
			title="How their activities went"
			look="open"
			help={`${answeredText(profile.summary)} ${costText(profile.cost)}`}
			notes={[
				"Every activity of theirs Xsocial collected, ever, not only lately, from how important Claude judged it, to your engagement with it, to their response.",
				"Your engagement is the most you did: a comment, else a like or a repost, else none. A like you took back doesn't count.",
				"Only a comment can get a response: a like or a reply from them on it, as LinkedIn's notifications told the Xsocial extension. Someone else's doesn't count.",
				"The cost is what Apify charged for every check of theirs. For the runs that checked every lead at once, each lead's share is the run's cost split evenly.",
			]}
		>
			<Flows stages={flow.stages} nodes={flow.nodes} links={flow.links} />
		</Section>
	);
}

/** The flow chart; a line saying so before anything of theirs is collected. */
function Flows({
	stages,
	nodes,
	links,
}: {
	/** The chart's columns' names: Importance, Your engagement, Their response. */
	stages: string[];
	/** Its blocks, each column's: High, Low | Comment, No engagement | … */
	nodes: FlowNode[];
	/** Its bands between blocks, each with how many went that way: High → Comment 3. */
	links: FlowLink[];
}) {
	if (links.length === 0) {
		return <p className="py-6 text-center text-body-md text-mute">Nothing of theirs yet.</p>;
	}
	return (
		<Flow
			label="How their activities went, from importance to your engagement to their response"
			stages={stages}
			nodes={nodes}
			links={links}
			format={activitiesText}
		/>
	);
}

/** In the shape of what comes: the title, the sections, and the properties beside them. */
function ProfileSkeleton() {
	return (
		<div className="flex min-h-full">
			<div className="mx-auto flex max-w-3xl flex-1 flex-col gap-6 px-8 py-8">
				<span className="sr-only">Loading this lead</span>
				<div className="flex items-center gap-4">
					<Skeleton className="size-12 rounded-full" />
					<div className="flex flex-1 flex-col gap-2">
						<Skeleton className="h-7 w-1/2" />
						<Skeleton className="h-4 w-2/3" />
					</div>
				</div>
				<Skeleton className="h-40 w-full rounded-md" />
				<Skeleton className="h-72 w-full rounded-md" />
			</div>
			<div className="flex w-80 shrink-0 flex-col gap-3 border-hairline border-s px-6 py-8">
				<Skeleton className="h-4 w-1/2" />
				<Skeleton className="h-4 w-full" />
				<Skeleton className="h-4 w-2/3" />
			</div>
		</div>
	);
}
