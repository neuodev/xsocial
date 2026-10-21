import {
	Avatar,
	Button,
	Flow,
	type FlowLink,
	type FlowNode,
	IconButton,
	LinkedinIcon,
	Page,
	Skeleton,
} from "@xsocial/ui";
import { ArrowLeft } from "lucide-react";

import { api, attempt, type Lead, type Profile, type Standing } from "@/api";
import { Section } from "@/components/analytics/section";
import { Unavailable } from "@/components/common/unavailable";
import { Weight, Year } from "@/components/profile/activity";
import { flowOf } from "@/components/profile/paths";
import {
	activitiesText,
	answeredText,
	costText,
	placeText,
	removedText,
	standingDetail,
	standingName,
	when,
} from "@/components/profile/sentences";
import { Timeline } from "@/components/profile/timeline";
import { date, leadLabel } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

// A lead's profile page, opened from the Leads screen (src-tauri/src/profile.rs): who they are,
// where they stand in the order a run checks leads, their activities over the year and by
// importance, how your engagements and their responses followed, and each activity with your
// engagements and their responses. Read again whenever the app says something changed.
//
//   ← Leads
//   LEAD
//   Jane Doe
//   [picture] (in)
//   Senior Recruiter at Fawry · Cairo, Egypt
//   Added Oct 10, 2026, 2:07 PM
//   Where they stand · Their year · How important their activities are · How their activities
//   went · Activities
export function LeadProfile({ leadId, onBack }: { leadId: string; onBack: () => void }) {
	const [profile] = useCommand(() => api.leadProfile(leadId), leadId);
	return (
		<Page eyebrow="Lead" title={titleOf(profile)}>
			<Back onBack={onBack} />
			<Body profile={profile} />
		</Page>
	);
}

// The page's title: the lead's name once loaded; "Lead" meanwhile, and when it failed.
function titleOf(profile: Loaded<Profile>): string {
	if (profile.state !== "ready") return "Lead";
	return leadLabel(profile.data.lead);
}

function Back({ onBack }: { onBack: () => void }) {
	return (
		<Button variant="ghost" className="flex items-center gap-1.5 self-start" onClick={onBack}>
			<ArrowLeft aria-hidden="true" className="size-4" />
			Leads
		</Button>
	);
}

function Body({ profile }: { profile: Loaded<Profile> }) {
	if (profile.state === "loading") return <ProfileSkeleton />;
	if (profile.state === "failed") return <Unavailable what="this lead" />;
	const { lead, standing, calendar, importance, timeline, older } = profile.data;
	return (
		<>
			<Who lead={lead} />
			<WhereTheyStand standing={standing} removedAt={lead.removedAt} />
			<Year calendar={calendar} />
			<Weight importance={importance} />
			<Together profile={profile.data} />
			<Timeline cards={timeline} older={older} />
		</>
	);
}

// Their picture with their LinkedIn profile beside it, as an icon, then what they do and where,
// and when they were added.
//
//   [picture] (in)
//   Senior Recruiter at Fawry · Cairo, Egypt
//   Added Oct 10, 2026, 2:07 PM
function Who({ lead }: { lead: Lead }) {
	const name = leadLabel(lead);
	return (
		<section className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-5">
			<div className="flex items-center gap-3">
				<Avatar label={name} url={lead.pictureUrl} size="lg" />
				<IconButton
					label={`${name} on LinkedIn`}
					icon={<LinkedinIcon />}
					onClick={() => attempt(() => api.openLinkedin(lead.linkedinUrl))}
				/>
			</div>
			<div className="min-w-0">
				<About lead={lead} />
				<p className="text-body-sm text-mute">Added {date(lead.createdAt)}</p>
			</div>
		</section>
	);
}

// "Senior Recruiter at Fawry · Cairo, Egypt", as the page they were added from showed it, else
// their profile's address.
function About({ lead }: { lead: Lead }) {
	const known = [lead.headline, lead.location].filter((part) => part !== null);
	if (known.length === 0) {
		return <p className="truncate font-mono text-body-sm text-body">{lead.linkedinUrl}</p>;
	}
	return (
		<p dir="auto" className="text-body-md text-body">
			{known.join(" · ")}
		</p>
	);
}

// Their tier and importance, what that means, their place in the next run, and when their
// posts were last checked and they last posted; for a lead off the list, that no run checks
// them.
//
//   Where they stand (i)
//   Active · high importance: 2nd of 1,332 leads in the next run.
//   Tier   Posted in the last 14 days, with a post of high importance in the last 60 days.
//   Last checked   Oct 20, 2026, 1:00 PM
//   Last posted    Oct 19, 2026, 9:12 AM
function WhereTheyStand({
	standing,
	removedAt,
}: {
	standing: Standing | null;
	removedAt: number | null;
}) {
	return (
		<Section
			title="Where they stand"
			help={standingHelp(standing, removedAt)}
			notes={[
				"Runs check your leads in this order: fresh ones first, then active, quiet and dormant ones. Within a tier, the leads checked longest ago go first, then those with more activities of high and medium importance, then those with your priority tags.",
				"The place is where they would be if a run started now. A run stops once its budget per run is spent, so a lead far down the list may wait for a later run.",
			]}
		>
			<StandingFacts standing={standing} />
		</Section>
	);
}

// The sentence under Where they stand.
function standingHelp(standing: Standing | null, removedAt: number | null): string {
	if (standing === null && removedAt !== null) return removedText(removedAt);
	if (standing === null) return "Not in the order yet: the next run reads it afresh.";
	return `${standingName(standing)}: ${placeText(standing)}.`;
}

function StandingFacts({ standing }: { standing: Standing | null }) {
	if (standing === null) return null;
	return (
		<dl className="grid grid-cols-[max-content_1fr] gap-x-6 gap-y-2 text-body-md">
			<Fact label="What it means" value={standingDetail(standing)} />
			<Fact label="Last checked" value={when(standing.checkedAt, "Never checked yet")} />
			<Fact
				label="Last active"
				value={when(standing.postedAt, "No activity of theirs collected")}
			/>
		</dl>
	);
}

function Fact({ label, value }: { label: string; value: string }) {
	return (
		<>
			<dt className="text-mute">{label}</dt>
			<dd className="text-ink">{value}</dd>
		</>
	);
}

// How their activities went, as a flow from how important each was, to your engagement with it,
// to their response to it (paths.ts), with how they responded and what checking them cost in a
// sentence over it. Pointing at a block or a band says how many went that way.
function Together({ profile }: { profile: Profile }) {
	const { stages, nodes, links } = flowOf(profile.paths);
	return (
		<Section
			title="How their activities went"
			help={`${answeredText(profile.summary)} ${costText(profile.cost)}`}
			notes={[
				"Every activity of theirs Xsocial collected, ever, not only lately, from how important Claude judged it, to your engagement with it, to their response.",
				"Your engagement is the most you did: a comment, else a like or a repost, else none. A like you took back doesn't count.",
				"Only a comment can get a response: a like or a reply from them on it, as LinkedIn's notifications told the Xsocial extension. Someone else's doesn't count.",
				"The cost is what Apify charged for every check of theirs. For the runs that checked every lead at once, each lead's share is the run's cost split evenly.",
			]}
		>
			<Flows stages={stages} nodes={nodes} links={links} />
		</Section>
	);
}

// The flow chart; a line saying so before anything of theirs is collected.
function Flows({
	stages,
	nodes,
	links,
}: {
	stages: string[];
	nodes: FlowNode[];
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

// In the shape of what comes: the header, the standing, the year, the importance cross, the flow
// chart and two activity cards.
function ProfileSkeleton() {
	return (
		<>
			<Skeleton className="h-24 w-full rounded-md" label="Loading this lead" />
			<Skeleton className="h-40 w-full rounded-md" />
			<Skeleton className="h-52 w-full rounded-md" />
			<Skeleton className="h-96 w-full rounded-md" />
			<Skeleton className="h-96 w-full rounded-md" />
			<Skeleton className="h-72 w-full rounded-md" />
			<Skeleton className="h-72 w-full rounded-md" />
		</>
	);
}
