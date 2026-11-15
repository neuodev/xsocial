import { type AdvocateId, BoostPartIdSchema } from "@xsocial/common";
import { REACTION_LOOKS } from "@xsocial/ui";

import type { Advocate, BoostPart, PubloraAccount } from "@/api";
import { upcoming } from "@/format";

/**
 * A publication's Boost section (boost.tsx; docs/advocacy.md, §8): what each part of its boost
 * reads as, and how a change to it shows at once while the app answers.
 */

/** One change to a boost, as it shows at once: a waiting part cancelled, a failed one retried. */
export type BoostChange =
	| { kind: "cancelled"; id: BoostPart["id"] }
	| { kind: "retried"; id: BoostPart["id"]; at: number };

/** What a stand-in id starts with, before the failed part's own: "pending:b1". */
const PENDING_PREFIX = "pending:";

/**
 * The boost's parts as `change` leaves them, as the API would: one cancelled stays, cancelled;
 * one retried stays, failed, with a copy due at once, under a stand-in id until the reload.
 *
 *   [like ✓ scheduled] + cancelled like   → [like cancelled]
 *   [like ✗ failed]    + retried like at 9 → [like failed, like scheduled due 9]
 */
export function applyBoostChange(parts: BoostPart[], change: BoostChange): BoostPart[] {
	if (change.kind === "cancelled") {
		return parts.map((part) => {
			if (part.id !== change.id) return part;
			return { ...part, status: "cancelled", updatedAt: Date.now() };
		});
	}
	const failedPart = parts.find((part) => part.id === change.id);
	if (failedPart === undefined) return parts;
	const retriedPart: BoostPart = {
		...failedPart,
		id: BoostPartIdSchema.parse(`${PENDING_PREFIX}${failedPart.id}`),
		status: "scheduled",
		dueAt: change.at,
		account: null,
		error: null,
		createdAt: change.at,
		updatedAt: change.at,
	};
	return [...parts, retriedPart];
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
