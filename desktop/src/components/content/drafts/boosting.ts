import { type AdvocateId, BoostPartIdSchema, type EngagementPart } from "@xsocial/common";
import { REACTION_LOOKS } from "@xsocial/ui";

import type {
	Advocate,
	AdvocatePart,
	Boost,
	BoostChoice,
	BoostPart,
	BoostSkip,
	PubloraAccount,
} from "@/api";
import { plural, upcoming } from "@/format";

/**
 * A publication's boost, in the composer's Boost property (advocates.tsx) and its Boost section
 * (boost.tsx; docs/advocacy.md, §4 and §8): what is chosen of it, what each part reads as, and how
 * a change to it shows at once while the app answers.
 */

/**
 * One change to a boost, as it shows at once: a waiting part cancelled (and left out from then
 * on), a failed one retried, or the choice made whole.
 */
export type BoostChange =
	| { kind: "cancelled"; id: BoostPart["id"] }
	| { kind: "retried"; id: BoostPart["id"]; at: number }
	| { kind: "chosen"; choice: BoostChoice };

/** What a stand-in id starts with, before the failed part's own: "pending:b1". */
const PENDING_PREFIX = "pending:";

/**
 * The boost as `change` leaves it, as the API would: a part cancelled stays, cancelled, and joins
 * the skips; one retried stays, failed, with a copy due at once, under a stand-in id until the
 * reload; a choice made replaces the choice, cancelling the waiting parts it leaves out (all of
 * them, turned off). Parts a choice takes back are planned by the API, shown once it answers.
 *
 *   [like scheduled]  + cancelled like          → [like cancelled], skips [like]
 *   [like failed]     + retried like at 9       → [like failed, like scheduled due 9]
 *   [like scheduled]  + chosen off              → [like cancelled], boosted false
 */
export function applyBoostChange(boost: Boost, change: BoostChange): Boost {
	if (change.kind === "cancelled") return applyCancel(boost, change.id);
	if (change.kind === "retried") return applyRetry(boost, change);
	const chosenBoost = { ...boost, ...change.choice };
	return {
		...chosenBoost,
		parts: boost.parts.map((part) => {
			if (part.status !== "scheduled" || isPartPlanned(chosenBoost, part)) return part;
			return { ...part, status: "cancelled", updatedAt: Date.now() };
		}),
	};
}

/** The boost with its part `id` cancelled and left out; unchanged for none such. */
function applyCancel(boost: Boost, id: BoostPart["id"]): Boost {
	const cancelledPart = boost.parts.find((part) => part.id === id);
	if (cancelledPart === undefined) return boost;
	const skip = { advocateId: cancelledPart.advocateId, part: cancelledPart.part };
	return {
		...boost,
		skips: addSkip(boost.skips, skip),
		parts: boost.parts.map((part) => {
			if (part.id !== id) return part;
			return { ...part, status: "cancelled", updatedAt: Date.now() };
		}),
	};
}

/** The boost with a copy of its failed part `retried.id` due at `retried.at`. */
function applyRetry(boost: Boost, retried: { id: BoostPart["id"]; at: number }): Boost {
	const failedPart = boost.parts.find((part) => part.id === retried.id);
	if (failedPart === undefined) return boost;
	const retriedPart: BoostPart = {
		...failedPart,
		id: BoostPartIdSchema.parse(`${PENDING_PREFIX}${failedPart.id}`),
		status: "scheduled",
		dueAt: retried.at,
		account: null,
		error: null,
		createdAt: retried.at,
		updatedAt: retried.at,
	};
	return { ...boost, parts: [...boost.parts, retriedPart] };
}

/** Whether `choice` keeps `part`'s advocate's part on the post: boosted, and not left out. */
function isPartPlanned(choice: BoostChoice, part: BoostPart): boolean {
	if (!choice.boosted) return false;
	return !isSkipped(choice.skips, { advocateId: part.advocateId, part: part.part });
}

/** Whether `skips` leaves `skip`'s part out. */
export function isSkipped(skips: BoostSkip[], skip: BoostSkip): boolean {
	return skips.some((listed) => listed.advocateId === skip.advocateId && listed.part === skip.part);
}

/** `skips` with `skip` among them, once. */
function addSkip(skips: BoostSkip[], skip: BoostSkip): BoostSkip[] {
	if (isSkipped(skips, skip)) return skips;
	return [...skips, skip];
}

/** `skips` without `skip`. */
function removeSkip(skips: BoostSkip[], skip: BoostSkip): BoostSkip[] {
	return skips.filter(
		(listed) => listed.advocateId !== skip.advocateId || listed.part !== skip.part,
	);
}

/** Each part an advocate commits to, as an engagement's part, in the order they go out. */
const PART_BY_COMMITMENT: { commitment: AdvocatePart; part: EngagementPart }[] = [
	{ commitment: "reacts", part: "reaction" },
	{ commitment: "reposts", part: "repost" },
	{ commitment: "comments", part: "comment" },
];

/**
 * The parts `advocate` commits to on each of the org's posts, in the order they go out.
 *
 *   reacts, comments, reposts → [reaction, repost, comment]; reacts only → [reaction]
 */
export function listCommittedParts(advocate: Advocate): EngagementPart[] {
	return PART_BY_COMMITMENT.filter((entry) => advocate[entry.commitment]).map(
		(entry) => entry.part,
	);
}

/** The advocates a boost plans for: those not paused (on leave). */
export function listBoostingAdvocates(advocates: Advocate[]): Advocate[] {
	return advocates.filter((advocate) => advocate.pausedAt === null);
}

/** The choice with `skip`'s part left out, or taken back when it was. */
export function toggleSkip(choice: BoostChoice, skip: BoostSkip): BoostChoice {
	if (isSkipped(choice.skips, skip)) return { ...choice, skips: removeSkip(choice.skips, skip) };
	return { ...choice, skips: addSkip(choice.skips, skip) };
}

/** The parts of `advocate`'s this choice keeps on the post. */
export function listKeptParts(choice: BoostChoice, advocate: Advocate): EngagementPart[] {
	return listCommittedParts(advocate).filter(
		(part) => !isSkipped(choice.skips, { advocateId: advocate.id, part }),
	);
}

/**
 * The choice with all of `advocate`'s parts left out, when any is kept; else all taken back.
 *
 *   Sara likes and reposts → neither; Sara neither → likes and reposts
 */
export function toggleAdvocate(choice: BoostChoice, advocate: Advocate): BoostChoice {
	const advocateSkips = listCommittedParts(advocate).map((part) => ({
		advocateId: advocate.id,
		part,
	}));
	const othersSkips = choice.skips.filter((skip) => skip.advocateId !== advocate.id);
	if (listKeptParts(choice, advocate).length > 0) {
		return { ...choice, skips: [...othersSkips, ...advocateSkips] };
	}
	return { ...choice, skips: othersSkips };
}

/** Each part's word in a boost's summary, one and many. */
const PART_WORDS: Record<EngagementPart, [string, string]> = {
	reaction: ["like", "likes"],
	comment: ["comment", "comments"],
	repost: ["repost", "reposts"],
};

/** The parts in the order a summary counts them: as docs/advocacy.md writes it. */
const SUMMARY_ORDER: EngagementPart[] = ["reaction", "comment", "repost"];

/**
 * A boost in one line: off, nobody, or how many advocates and how many of each part it plans
 * for each LinkedIn post; a part none keeps is not named.
 *
 *   off → "Off"; no advocate keeps a part → "No advocates"; only Jane, paused → "No advocates: 1 paused"
 *   Sara (like, repost) and Tom (like) → "2 advocates · 2 likes · 1 repost"
 */
export function summarizeBoost({
	choice,
	advocates,
}: {
	choice: BoostChoice;
	advocates: Advocate[];
}): string {
	if (!choice.boosted) return "Off";
	const keptParts = listBoostingAdvocates(advocates).map((advocate) =>
		listKeptParts(choice, advocate),
	);
	const advocatesOn = keptParts.filter((parts) => parts.length > 0).length;
	const pausedCount = advocates.length - listBoostingAdvocates(advocates).length;
	if (advocatesOn === 0 && pausedCount > 0) return `No advocates: ${pausedCount} paused`;
	if (advocatesOn === 0) return "No advocates";
	const partCounts = SUMMARY_ORDER.map((part) => ({
		part,
		count: keptParts.filter((parts) => parts.includes(part)).length,
	}))
		.filter((partCount) => partCount.count > 0)
		.map((partCount) => plural(partCount.count, ...PART_WORDS[partCount.part]));
	return [plural(advocatesOn, "advocate", "advocates"), ...partCounts].join(" · ");
}

/** Whether `part` was just retried, not yet saved: shown without its buttons, which need it. */
export function isPendingPart(part: BoostPart): boolean {
	return part.id.startsWith(PENDING_PREFIX);
}

/**
 * A part as its row names it: its reaction's name, "Repost", or "Comment".
 *
 *   reaction like → "Like"; repost → "Repost"
 */
export function labelPart(part: BoostPart): string {
	if (part.part === "reaction") return REACTION_LOOKS[part.reaction].label;
	if (part.part === "repost") return "Repost";
	return "Comment";
}

/**
 * Where a part stands, in a word or a few: when it goes, that it is going or went, or why not.
 *
 * | status    | reads                       |
 * | --------- | --------------------------- |
 * | scheduled | "Due Sat 8:27 AM"           |
 * | sending   | "Sending"                   |
 * | done      | "Sent"                      |
 * | failed    | "Failed: Publora is down"   |
 * | cancelled | "Cancelled"                 |
 */
export function describePartStanding(part: BoostPart): string {
	if (part.status === "scheduled") return `Due ${upcoming(part.dueAt)}`;
	if (part.status === "sending") return "Sending";
	if (part.status === "done") return "Sent";
	if (part.status === "cancelled") return "Cancelled";
	if (part.error === null) return "Failed";
	return `Failed: ${part.error}`;
}

/**
 * The account the advocate `advocateId` engages as; null for one since removed, or whose account
 * the list doesn't hold.
 */
export function findAdvocateAccount({
	advocateId,
	advocates,
	accounts,
}: {
	advocateId: AdvocateId;
	advocates: Advocate[];
	accounts: PubloraAccount[];
}): PubloraAccount | null {
	const advocate = advocates.find((listed) => listed.id === advocateId);
	if (advocate === undefined) return null;
	const account = accounts.find((listed) => listed.id === advocate.accountId);
	if (account === undefined) return null;
	return account;
}

/**
 * An advocate's name, by their account's: Publora's name for it, else its handle, else its id;
 * "An advocate" with no account known.
 */
export function nameAdvocate(account: PubloraAccount | null): string {
	if (account === null) return "An advocate";
	if (account.name !== null) return account.name;
	if (account.username !== null) return account.username;
	return account.platformId;
}
