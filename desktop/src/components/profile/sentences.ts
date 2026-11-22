import type { ProfileSummary, Standing } from "@/api";
import { standingText } from "@/components/leads/criteria";
import { TIER_LABELS } from "@/components/runs/tiers";
import { count, date, dollars } from "@/format";

// What a lead's profile says in words (profile.tsx), kept apart from React so each sentence is
// tested on its own (sentences.test.ts).

const ordinals = new Intl.PluralRules("en", { type: "ordinal" });

const SUFFIXES: Record<Intl.LDMLPluralRule, string> = {
	zero: "th",
	one: "st",
	two: "nd",
	few: "rd",
	many: "th",
	other: "th",
};

// A place in English: 1 → "1st", 2 → "2nd", 3 → "3rd", 11 → "11th", 22 → "22nd", 1332 →
// "1,332nd".
export function ordinal(place: number): string {
	return `${count(place)}${SUFFIXES[ordinals.select(place)]}`;
}

// The tiers whose leads are split by the importance of their posts (leads/criteria.ts).
const BANDED: readonly Standing["tier"][] = ["active", "quiet"];

// Where the lead stands, named: its tier and, for an active or quiet lead, its importance.
//
// | tier, band       | name                     |
// | ---------------- | ------------------------ |
// | active, high     | "Active · high importance" |
// | quiet, other     | "Quiet · other importance" |
// | fresh, other     | "Fresh"                  |
export function standingName(standing: Standing): string {
	const tier = TIER_LABELS[standing.tier].name;
	if (!BANDED.includes(standing.tier)) return tier;
	return `${tier} · ${standing.band} importance`;
}

// What its tier and band mean, as the Leads screen's header says them: "Posted in the last 14
// days, with a post of high importance in the last 60 days."; its band left out for a fresh or
// dormant lead, whose posts are not judged.
export function standingDetail(standing: Standing): string {
	return `${standingText(standing.tier, judgedBand(standing))}.`;
}

// Its band, for an active or quiet lead; null for a fresh or dormant one.
function judgedBand(standing: Standing): Standing["band"] | null {
	if (!BANDED.includes(standing.tier)) return null;
	return standing.band;
}

// Its place in the next run: "2nd of 1,332 leads in the next run".
export function placeText(standing: Standing): string {
	return `${ordinal(standing.place)} of ${count(standing.of)} leads in the next run`;
}

// The sentence under Where they stand for a lead off the list, which no run checks:
// "Removed from your list on Oct 12, 2026, 9:00 AM: no run checks them."
export function removedText(removedAt: number): string {
	return `Removed from your list on ${date(removedAt)}: no run checks them.`;
}

// The sentence under Where they stand for an archived lead, out of runs until unarchived:
// "Archived on Oct 12, 2026, 9:00 AM: no run checks them until you unarchive them."
export function archivedText(archivedAt: number): string {
	return `Archived on ${date(archivedAt)}: no run checks them until you unarchive them.`;
}

// When something last happened, or that it never did: `when` at 1791… → "Oct 20, 2026, 8:00
// AM"; null → `never`.
export function when(at: number | null, never: string): string {
	if (at === null) return never;
	return date(at);
}

// How the lead responded to the user's engagements, as the summary's sentence opens. Only a
// comment can get a response (a like or a reply), so it counts the user's comments.
//
// | your comments, responded to | text                                                    |
// | --------------------------- | ------------------------------------------------------- |
// | 0, 0                        | "No engagement of yours they could respond to yet."     |
// | 3, 0                        | "No response from them to your 3 comments yet."         |
// | 3, 2                        | "They responded to 2 of your 3 comments."               |
// | 1, 1                        | "They responded to your comment."                       |
export function answeredText(summary: ProfileSummary): string {
	const comments = summary.yourComments;
	if (comments === 0) return "No engagement of yours they could respond to yet.";
	if (summary.answered === 0) {
		return `No response from them to your ${commentsText(comments)} yet.`;
	}
	if (comments === 1) return "They responded to your comment.";
	return `They responded to ${count(summary.answered)} of your ${commentsText(comments)}.`;
}

// What checking them cost, as the summary's sentence ends.
//
// | usd, checks | text                                          |
// | ----------- | --------------------------------------------- |
// | 0.12, 40    | "Checking them cost $0.12 over 40 checks."    |
// | 0.002, 1    | "Checking them cost $0.00 over 1 check."      |
// | 0, 0        | "No check of theirs has a cost from Apify yet." |
export function costText(cost: { usd: number; checks: number }): string {
	if (cost.checks === 0) return "No check of theirs has a cost from Apify yet.";
	const checks = cost.checks === 1 ? "1 check" : `${count(cost.checks)} checks`;
	return `Checking them cost ${dollars(cost.usd)} over ${checks}.`;
}

// A number of their activities in words: 0 → "No activities", 1 → "1 activity", 1332 → "1,332
// activities".
export function activitiesText(value: number): string {
	if (value === 0) return "No activities";
	if (value === 1) return "1 activity";
	return `${count(value)} activities`;
}

// "1 comment", "3 comments".
function commentsText(comments: number): string {
	if (comments === 1) return "1 comment";
	return `${count(comments)} comments`;
}
