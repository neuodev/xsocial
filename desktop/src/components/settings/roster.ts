import { AdvocateIdSchema, type PubloraAccountId, type UserId } from "@xsocial/common";
import { filter, isTruthy, pipe } from "remeda";

import type { Advocate, AdvocateChange, AdvocatePart, PubloraAccount } from "@/api";

/**
 * Settings → Advocates' roster (advocates.tsx; docs/advocacy.md, §3): every LinkedIn account of
 * the org's, across every key, each with its advocate when it is one, narrowed by the filters;
 * and how a change to the advocates shows at once, while the app answers.
 */

/** One row of the roster: an account, and its advocate; none while it isn't one. */
export type RosterRow = { account: PubloraAccount; advocate: Advocate | null };

/** Which rows the roster shows by whether each is an advocate. */
export const CHOSEN_FILTERS = ["all", "chosen", "unchosen"] as const;
export type ChosenFilter = (typeof CHOSEN_FILTERS)[number];

/** The owner filter's values beyond a member's id: every owner, the org's, nobody's. */
export const ANY_OWNER = "all";
export const ORG_OWNER = "org";
export const NO_OWNER = "nobody";

/** The key filter's value for every key. */
export const ANY_KEY = "all";

/** The roster's filters, as their menus hold them: "all" for each not narrowing. */
export type RosterFilters = {
	chosen: ChosenFilter;
	/** A key's id, or `ANY_KEY`. */
	key: string;
	/** A member's id, `ORG_OWNER`, `NO_OWNER`, or `ANY_OWNER`. */
	owner: string;
};

export const NO_FILTERS: RosterFilters = { chosen: "all", key: ANY_KEY, owner: ANY_OWNER };

/** Whether any filter narrows the roster. `NO_FILTERS` → false; `{ chosen: "chosen", … }` → true. */
export function isFiltered(filters: RosterFilters): boolean {
	return filters.chosen !== "all" || filters.key !== ANY_KEY || filters.owner !== ANY_OWNER;
}

/** Whether the row's account is an advocate paused (on leave). */
export function isPaused(row: RosterRow): boolean {
	return row.advocate !== null && row.advocate.pausedAt !== null;
}

/**
 * The roster's rows: the org's LinkedIn accounts, in the order loaded (by name), each with its
 * advocate, those the filters leave.
 *
 *   accounts [Jane, Tom, Jane on X], advocates [Jane's], chosen "unchosen" → [Tom]
 */
export function buildRoster({
	accounts,
	advocates,
	filters,
}: {
	accounts: PubloraAccount[];
	advocates: Advocate[];
	filters: RosterFilters;
}): RosterRow[] {
	const advocateByAccountId = new Map(
		advocates.map((advocate) => [advocate.accountId, advocate] as const),
	);
	return pipe(
		accounts,
		filter((account) => account.platform === "linkedin"),
		filter((account) => isReachedByKey(account, filters.key)),
		filter((account) => isOwnedBy(account, filters.owner)),
		(linkedinAccounts) =>
			linkedinAccounts.map((account) => ({
				account,
				advocate: advocateByAccountId.get(account.id) ?? null,
			})),
		filter((row) => isShownByChosenFilter(row, filters.chosen)),
	);
}

/** Whether `key` reaches `account`; any account for `ANY_KEY`. */
function isReachedByKey(account: PubloraAccount, key: string): boolean {
	if (key === ANY_KEY) return true;
	return account.keyIds.some((keyId) => keyId === key);
}

/**
 * Whether `account` is `owner`'s.
 *
 * | owner filter | the account is   | matches |
 * | ------------ | ---------------- | ------- |
 * | all          | anyone's         | yes     |
 * | org          | the org's        | yes     |
 * | nobody       | nobody's         | yes     |
 * | u1           | member u1's      | yes     |
 * | u1           | member u2's      | no      |
 */
function isOwnedBy(account: PubloraAccount, owner: string): boolean {
	if (owner === ANY_OWNER) return true;
	if (account.owner === null) return owner === NO_OWNER;
	if (account.owner.kind === "org") return owner === ORG_OWNER;
	return account.owner.memberId === owner;
}

/** Whether a row is shown by the chosen filter: an advocate's for "chosen", the rest otherwise. */
function isShownByChosenFilter(row: RosterRow, chosen: ChosenFilter): boolean {
	if (chosen === "all") return true;
	return (row.advocate !== null) === (chosen === "chosen");
}

/**
 * Whether the user may choose, change or remove the advocate of `account`, as the API decides: an
 * admin any, a member only an account that is theirs.
 */
export function mayManage({
	isAdmin,
	userId,
	account,
}: {
	isAdmin: boolean;
	userId: UserId;
	account: PubloraAccount;
}): boolean {
	if (isAdmin) return true;
	return account.owner?.kind === "member" && account.owner.memberId === userId;
}

/**
 * The accounts "Choose" makes advocates: those shown that are none yet and the user may manage.
 *
 *   rows [Jane (advocate), Tom, Sara (another member's)], a member who owns Tom → [Tom]
 */
export function listChoosableIds({
	rows,
	isAdmin,
	userId,
}: {
	rows: RosterRow[];
	isAdmin: boolean;
	userId: UserId;
}): PubloraAccountId[] {
	return rows
		.filter((row) => row.advocate === null && mayManage({ isAdmin, userId, account: row.account }))
		.map((row) => row.account.id);
}

/**
 * Whether `part` is the only one `advocate` commits to: turning it off would leave none, which
 * the API refuses, so its toggle stays on.
 *
 *   reacts only → isLastPart(reacts) true; reacts and comments → false
 */
export function isLastPart(advocate: Advocate, part: AdvocatePart): boolean {
	const partsOn = [advocate.reacts, advocate.comments, advocate.reposts].filter(isTruthy);
	return advocate[part] && partsOn.length === 1;
}

/**
 * One change to the advocates, as it shows at once while the app answers: accounts chosen (their
 * advocates under stand-in ids), one advocate changed, or one removed.
 */
export type AdvocateListChange =
	| { kind: "chosen"; advocates: Advocate[] }
	| { kind: "changed"; id: Advocate["id"]; change: AdvocateChange; at: number }
	| { kind: "removed"; id: Advocate["id"] };

/** What a stand-in id starts with, before the account's id: "pending:a1". */
const PENDING_PREFIX = "pending:";

/**
 * The advocates as `change` leaves them, as the API would: those chosen added unless their account
 * is one already; one changed with its parts, `about` (trimmed, blank none) and pause (kept from
 * its first moment); one removed gone.
 *
 *   [Jane] + chosen [Jane, Tom]          → [Jane, Tom]
 *   [Tom ♡💬↻] + changed { reposts: false } → [Tom ♡💬]
 *   [Jane, Tom] + removed Jane           → [Tom]
 */
export function applyAdvocateChange(advocates: Advocate[], change: AdvocateListChange): Advocate[] {
	if (change.kind === "removed") return advocates.filter((advocate) => advocate.id !== change.id);
	if (change.kind === "chosen") {
		const chosenAccountIds = new Set(advocates.map((advocate) => advocate.accountId));
		const newAdvocates = change.advocates.filter(
			(advocate) => !chosenAccountIds.has(advocate.accountId),
		);
		return [...advocates, ...newAdvocates];
	}
	return advocates.map((advocate) => {
		if (advocate.id !== change.id) return advocate;
		return applyChangeToAdvocate(advocate, change.change, change.at);
	});
}

/**
 * `advocate` with `change` made at `at`: each part given replaces its own; `about` trimmed, blank
 * or null forgetting it; paused, the first moment kept; back, none.
 */
function applyChangeToAdvocate(advocate: Advocate, change: AdvocateChange, at: number): Advocate {
	return {
		...advocate,
		reacts: change.reacts ?? advocate.reacts,
		comments: change.comments ?? advocate.comments,
		reposts: change.reposts ?? advocate.reposts,
		about: decideAbout(advocate.about, change.about),
		pausedAt: decidePausedAt(advocate.pausedAt, change.paused, at),
		updatedAt: at,
	};
}

/**
 * The `about` a change leaves: as it was when not given; none when null or blank; else trimmed.
 *
 *   "Sales", undefined → "Sales"; "Sales", "  " → null; null, " Head of Sales " → "Head of Sales"
 */
function decideAbout(about: string | null, given: string | null | undefined): string | null {
	if (given === undefined) return about;
	if (given === null) return null;
	const trimmed = given.trim();
	if (trimmed === "") return null;
	return trimmed;
}

/**
 * When the advocate is paused after a change: as it was when not given; its first moment kept
 * when paused again, `at` when paused anew; none when brought back.
 */
function decidePausedAt(
	pausedAt: number | null,
	paused: boolean | undefined,
	at: number,
): number | null {
	if (paused === undefined) return pausedAt;
	if (!paused) return null;
	return pausedAt ?? at;
}

/**
 * The advocate of `accountId` just chosen by `by`, under a stand-in id ("pending:<account id>")
 * until its own comes back with the reload: every part on, active.
 */
export function makePendingAdvocate({
	accountId,
	by,
	at,
}: {
	accountId: PubloraAccountId;
	by: UserId;
	/** When it was chosen, in milliseconds since the epoch. */
	at: number;
}): Advocate {
	return {
		id: AdvocateIdSchema.parse(`${PENDING_PREFIX}${accountId}`),
		accountId,
		reacts: true,
		comments: true,
		reposts: true,
		about: null,
		pausedAt: null,
		createdBy: by,
		updatedBy: by,
		createdAt: at,
		updatedAt: at,
	};
}

/** Whether `advocate` was just chosen, not yet saved: shown without its controls, which need it. */
export function isPendingAdvocate(advocate: Advocate): boolean {
	return advocate.id.startsWith(PENDING_PREFIX);
}
