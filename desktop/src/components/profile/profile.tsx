import type { LeadId } from "@xsocial/common";
import {
	Avatar,
	Flow,
	type FlowLink,
	type FlowNode,
	IconButton,
	LinkedinIcon,
	quoteSource,
	Skeleton,
} from "@xsocial/ui";
import {
	Activity,
	Archive,
	ArchiveRestore,
	CalendarPlus,
	Gauge,
	ListOrdered,
	RefreshCw,
} from "lucide-react";
import type { ReactNode } from "react";

import { api, type Lead, type Profile, type Standing, toastFailure } from "@/api";
import type { Topic } from "@/changes";
import { Notes, Section } from "@/components/analytics/section";
import { Unavailable } from "@/components/common/unavailable";
import { Employers } from "@/components/companies/employers";
import { BarActions } from "@/components/frame";
import { Card, Field, FieldText, Sidebar, SidebarSkeleton } from "@/components/issues/sidebar";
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
import { StageCard } from "@/components/profile/stage";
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
 * are, how they went, and each activity, as open sections under hairlines; beside it, the
 * sidebar's cards, as Linear's issue page has them (`Properties`): their stage and what Xsocial
 * recommends (stage.tsx), where they stand in the order a run checks leads, their properties
 * (tags, companies, added, LinkedIn), and your notes on engaging with them. Archiving is the
 * bar's icon button. Read again whenever the app says something changed.
 *
 *   Leads › Jane Doe                                                           (🗄)
 *   (picture) Jane Doe                             ┌ Stage          (✉✓) (✪) (i) ┐
 *   Senior Recruiter at Fawry · Cairo, Egypt       │ Stage    • Warm  since Nov 20 │
 *   ────────────────────────────────────────────── └──────────────────────────────┘
 *   Their year (i)                                 ┌ Where they stand        (i) ┐
 *   [calendar]                                     │ Tier     Active · high       │
 *   ────────────────────────────────────────────── └──────────────────────────────┘
 *   How important their activities are · …         ┌ Properties ──────────────────┐
 *                                                  │ Tags     🏷 Decision maker    │
 *                                                  └──────────────────────────────┘
 *
 * The panel's bar names the lead after the screen: "Leads › Jane Doe", "Leads" going back.
 */
export function LeadProfile({ leadId, onBack }: { leadId: LeadId; onBack: () => void }) {
	const [profile, reload] = useCommand(() => api.leadProfile(leadId), leadId, {
		topics: PROFILE_TOPICS,
	});
	useDetail(writeProfileTitle(profile), onBack);
	return <Body profile={profile} reload={reload} />;
}

/** Writes the page's title: the lead's name once loaded; "Lead" meanwhile, and when it failed. */
function writeProfileTitle(profile: Loaded<Profile>): string {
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
			<ShelveAction lead={profile.data.lead} reload={reload} />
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
	const leadName = leadLabel(lead);
	return (
		<header className="flex items-center gap-4 pb-8">
			<Avatar label={leadName} url={lead.pictureUrl} size="lg" />
			<div className="min-w-0">
				<h1 dir="auto" className="text-heading-lg text-ink">
					{leadName}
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
	const knownParts = [lead.headline, lead.location].filter((part) => part !== null);
	if (knownParts.length === 0) return null;
	return (
		<p dir="auto" className="mt-1 text-body-md text-mute">
			{knownParts.join(" · ")}
		</p>
	);
}

/**
 * The sidebar of their properties, Linear's issue page's (issues/sidebar.tsx): cards down the
 * page's right side, each a titled group, a name in grey beside each value. Their stage first,
 * with what Xsocial recommends (stage.tsx); then where they stand in the order a run checks
 * leads; then their properties, their tags and the companies they work at picked in place
 * (tagging/picker.tsx, companies/employers.tsx); then your notes on engaging with them.
 *
 *   ┌ Stage               (✉✓) (✪) (i) ┐
 *   │ Stage     • Warm  since Nov 20   │
 *   └──────────────────────────────────┘
 *   ┌ Where they stand            (i) ┐
 *   │ Tier      Fresh                  │
 *   │ Place     1st of 277 leads       │
 *   └──────────────────────────────────┘
 *   ┌ Properties ──────────────────────┐
 *   │ Tags      🏷 HR, HR2              │
 *   │ LinkedIn  in linkedin.com/in/…    │
 *   └──────────────────────────────────┘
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
		<Sidebar label="The lead's properties">
			<StageCard leadId={lead.id} />
			<Card title="Where they stand" actions={<Notes notes={STANDING_NOTES} />}>
				<StandingFields standing={standing} lead={lead} />
			</Card>
			<Card title="Properties">
				<Field name="Tags">
					<TagsPicker
						tagged={{ subject: "lead", id: lead.id }}
						tagIds={lead.tagIds}
						reload={reload}
					/>
				</Field>
				<Field name="Companies">
					<Employers leadId={lead.id} />
				</Field>
				<Field name="Added">
					<FieldText icon={<CalendarPlus aria-hidden="true" />}>{date(lead.createdAt)}</FieldText>
				</Field>
				<Field name="LinkedIn">
					<button
						type="button"
						onClick={() => toastFailure(api.openLinkedin(lead.linkedinUrl))}
						className="flex h-8 w-full min-w-0 cursor-pointer items-center gap-2 rounded-sm px-2 text-start text-body-sm text-ink transition-colors hover:bg-hairline-soft"
					>
						<LinkedinIcon className="size-3.5 shrink-0 text-body" />
						<span className="min-w-0 truncate">{bareUrl(lead.linkedinUrl)}</span>
					</button>
				</Field>
			</Card>
			<Card label="Notes">
				<div className="p-2">
					<LeadNotes lead={lead} />
				</div>
			</Card>
		</Sidebar>
	);
}

/**
 * Archives the lead, out of runs and the review (Unarchive, once archived, puts them back), as
 * Linear puts an issue's actions: an icon button at the right end of the page's bar, named in its
 * tooltip, never a button in the properties. Nothing for a lead removed from the list, which only
 * adding again brings back.
 *
 * Optimistic (hooks/optimistic/saved.ts): the icon turns into the other at once, held until the
 * page reads itself again (`reload`); a refusal toasts, and the reload turns it back.
 *
 *   Leads › Jane Doe                                                          (🗄)
 */
function ShelveAction({ lead, reload }: { lead: Lead; reload: () => Promise<void> }) {
	const [isArchived, setArchived] = useSaved({
		saved: lead.archivedAt !== null,
		save: (archive) => chooseShelveCommand(archive)([lead.id]),
		reload,
	});
	if (lead.removedAt !== null) return null;
	return (
		<BarActions>
			<IconButton
				label={`${writeShelveLabel(isArchived)} ${leadLabel(lead)}`}
				icon={<ShelveIcon archived={isArchived} />}
				onClick={() => setArchived(!isArchived)}
			/>
		</BarActions>
	);
}

/** Chooses what archiving (`archive`) or unarchiving a lead asks the app. */
function chooseShelveCommand(archive: boolean): (ids: LeadId[]) => Promise<number> {
	if (archive) return api.archiveLeads;
	return api.unarchiveLeads;
}

/** Writes Shelve's label: "Unarchive" for an archived lead, "Archive" for one on the list. */
function writeShelveLabel(archived: boolean): string {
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
 * Where they stand's fields: for a lead out of runs, removed or archived (in that order: a
 * removed lead may have been archived first), or not yet in the order, why; else their tier and
 * band (what it means in its tooltip), their place in the next run, and when their posts were
 * last checked and they were last active.
 *
 *   Tier      Active · high importance
 *   Place     2nd of 1,332 leads in the next run
 *   Checked   Oct 20, 2026, 1:00 PM
 *   Active    Oct 19, 2026, 9:12 AM
 */
function StandingFields({ standing, lead }: { standing: Standing | null; lead: Lead }) {
	if (standing === null && lead.removedAt !== null) {
		return <StandingNote>{removedText(lead.removedAt)}</StandingNote>;
	}
	if (standing === null && lead.archivedAt !== null) {
		return <StandingNote>{archivedText(lead.archivedAt)}</StandingNote>;
	}
	if (standing === null) {
		return <StandingNote>Not in the order yet: the next run reads it afresh.</StandingNote>;
	}
	return (
		<>
			<Field name="Tier">
				<span title={standingDetail(standing)} className="flex w-full min-w-0">
					<FieldText icon={<Gauge aria-hidden="true" />}>{standingName(standing)}</FieldText>
				</span>
			</Field>
			<Field name="Place">
				<FieldText icon={<ListOrdered aria-hidden="true" />}>{placeText(standing)}</FieldText>
			</Field>
			<Field name="Checked">
				<FieldText icon={<RefreshCw aria-hidden="true" />}>
					{when(standing.checkedAt, "Never yet")}
				</FieldText>
			</Field>
			<Field name="Active">
				<FieldText icon={<Activity aria-hidden="true" />}>
					{when(standing.postedAt, "Nothing collected")}
				</FieldText>
			</Field>
		</>
	);
}

/** Why a lead has no place in the order, a field of its own: "Runs" beside the sentence. */
function StandingNote({ children }: { children: ReactNode }) {
	return (
		<Field name="Runs" align="top">
			<FieldText icon={<Gauge aria-hidden="true" />} wrap>
				{children}
			</FieldText>
		</Field>
	);
}

/**
 * How their activities went, as a flow from how important each was, to your engagement with it,
 * to their response to it (paths.ts), with how they responded and what checking them cost in a
 * sentence over it. Pointing at a block or a band says how many went that way.
 */
function Together({ profile }: { profile: Profile }) {
	const activityFlow = flowOf(profile.paths);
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
			<Flows stages={activityFlow.stages} nodes={activityFlow.nodes} links={activityFlow.links} />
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
			<SidebarSkeleton />
		</div>
	);
}
