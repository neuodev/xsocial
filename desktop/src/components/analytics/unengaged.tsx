import { Avatar } from "@xsocial/ui";

import { api, attempt, type LeadsAnalytics } from "@/api";
import { leadsCount, Section } from "@/components/analytics/section";
import { ago, count, leadLabel, plural } from "@/format";

type Funnel = LeadsAnalytics["funnel"];
type Lead = LeadsAnalytics["unengaged"][number];

// The active leads the user hasn't engaged with, by name: the funnel's drop from Active to You
// engaged, as a short list to act on, the ones with the most important posts first
// (src-tauri/src/analytics/leads.rs, `rank`). Each name opens the lead's LinkedIn profile.
//
//   Active leads you haven't engaged with (i)
//   52 of the 167 leads that posted or commented in the last 30 days got no like, repost or
//   comment from you. Here are the 10 to start with.
//   [avatar] Sara Ali                           2 high, 1 medium of 5 posts and comments
//            SR HR at Estarta Solutions                                  latest 2 days ago
export function Unengaged({
	leads,
	funnel,
	days,
}: {
	leads: readonly Lead[];
	funnel: Funnel;
	days: number;
}) {
	return (
		<Section
			title="Active leads you haven't engaged with"
			help={unengagedHelp({ funnel, shown: leads.length, days })}
			notes={[
				`Lists the leads on your list today that posted or commented in the last ${days} days, where you haven't liked, reposted or commented on anything of theirs in those days. A like you took back doesn't count.`,
				"The leads with the most posts and comments Claude judged of high importance come first, then those with the most of medium importance, then those who posted most recently.",
				"Shows the first 10. All of them are the drop from Active to You engaged in the funnel above.",
				"High and medium are the importance Claude gives each post and comment it reads, as you set it up in Settings.",
			]}
		>
			<Rows leads={leads} />
		</Section>
	);
}

// The sentence under the title, with the numbers: how many active leads you haven't engaged
// with, out of how many active ones, and whether the list shows only the first of them.
//
// | active, engaged, shown | sentence                                                           |
// | ---------------------- | ------------------------------------------------------------------ |
// | 0, 0, 0                | "None of your leads posted or commented in the last 30 days, so    |
// |                        | there's no one to engage with yet."                                |
// | 167, 167, 0            | "You engaged with all 167 leads that posted or commented in the    |
// |                        | last 30 days."                                                     |
// | 167, 164, 3            | "3 of the 167 leads that posted or commented in the last 30 days   |
// |                        | got no like, repost or comment from you."                          |
// | 167, 115, 10           | "52 of the 167 leads … from you. Here are the 10 to start with."   |
export function unengagedHelp({
	funnel,
	shown,
	days,
}: {
	funnel: Funnel;
	shown: number;
	days: number;
}): string {
	const left = funnel.active - funnel.engaged;
	const active = `${leadsCount(funnel.active)} that posted or commented in the last ${days} days`;
	if (funnel.active === 0)
		return `None of your leads posted or commented in the last ${days} days, so there's no one to engage with yet.`;
	if (left === 0) return `You engaged with all ${active}.`;
	const sentence = `${count(left)} of the ${active} got no like, repost or comment from you.`;
	if (shown >= left) return sentence;
	return `${sentence} Here are the ${count(shown)} to start with.`;
}

// One row a lead; nothing when there is none, as the sentence above already says why.
function Rows({ leads }: { leads: readonly Lead[] }) {
	if (leads.length === 0) return null;
	const now = Date.now();
	return (
		<ul className="divide-y divide-hairline">
			{leads.map((lead) => (
				<Row key={lead.id} lead={lead} now={now} />
			))}
		</ul>
	);
}

//   [avatar] Sara Ali                           2 high, 1 medium of 5 posts and comments
//            SR HR at Estarta Solutions                                  latest 2 days ago
function Row({ lead, now }: { lead: Lead; now: number }) {
	const name = leadLabel(lead);
	return (
		<li className="flex items-center gap-3 py-3">
			<Avatar label={name} url={lead.pictureUrl} size="md" />
			<div className="min-w-0 flex-1">
				<button
					type="button"
					className="cursor-pointer text-label-sm text-ink hover:text-link hover:underline"
					onClick={() => attempt(() => api.openLinkedin(lead.linkedinUrl))}
				>
					<bdi>{name}</bdi>
				</button>
				<Headline headline={lead.headline} />
			</div>
			<div className="flex shrink-0 flex-col items-end text-body-sm">
				<span className="text-ink tabular-nums">{activityText(lead)}</span>
				<span className="text-mute">latest {ago(lead.latestAt, now)}</span>
			</div>
		</li>
	);
}

// What they do, as the page they were added from showed it; nothing when it showed none.
function Headline({ headline }: { headline: string | null }) {
	if (headline === null) return null;
	return (
		<p dir="auto" className="truncate text-body-sm text-mute">
			{headline}
		</p>
	);
}

// What a lead did over the days, as its row says it: how many of its posts and comments were of
// high and of medium importance, leaving out an importance it has none of, out of how many.
//
// | activities, high, medium | text                                         |
// | ------------------------ | -------------------------------------------- |
// | 5, 2, 1                  | "2 high, 1 medium of 5 posts and comments"   |
// | 3, 0, 2                  | "2 medium of 3 posts and comments"           |
// | 1, 1, 0                  | "1 high of 1 post or comment"                |
// | 4, 0, 0                  | "4 posts and comments"                       |
export function activityText(lead: Pick<Lead, "activities" | "high" | "medium">): string {
	const all = plural(lead.activities, "post or comment", "posts and comments");
	const important = [
		{ value: lead.high, name: "high" },
		{ value: lead.medium, name: "medium" },
	]
		.filter(({ value }) => value > 0)
		.map(({ value, name }) => `${count(value)} ${name}`);
	if (important.length === 0) return all;
	return `${important.join(", ")} of ${all}`;
}
