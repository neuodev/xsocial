import {
	AdvocateIdSchema,
	PubloraAccountIdSchema,
	PubloraKeyIdSchema,
	UserIdSchema,
} from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Advocate, Owner, Platform, PubloraAccount } from "@/api";
import {
	applyAdvocateChange,
	buildRoster,
	isLastPart,
	isPendingAdvocate,
	listChoosableIds,
	makePendingAdvocate,
	mayManage,
	NO_FILTERS,
} from "@/components/settings/roster";

const omarId = UserIdSchema.parse("omar");
const acmeKeyId = PubloraKeyIdSchema.parse("k1");
const agencyKeyId = PubloraKeyIdSchema.parse("k2");

/** The org's account `id` on `platform`, reached by `keyIds`, whose `owner` says. */
function account({
	id,
	platform = "linkedin",
	keyIds = [acmeKeyId],
	owner = null,
}: {
	id: string;
	platform?: Platform;
	keyIds?: PubloraAccount["keyIds"];
	owner?: Owner | null;
}): PubloraAccount {
	return {
		id: PubloraAccountIdSchema.parse(id),
		platformId: `${platform}-${id}`,
		platform,
		name: id,
		username: null,
		pictureUrl: null,
		profileUrl: null,
		connectionStatus: "active",
		owner,
		keyIds,
		seenAt: 1,
		createdAt: 1,
		updatedAt: 1,
	};
}

/** The advocate `id` of account `accountId`, committing to every part, active. */
function advocate(id: string, accountId: string): Advocate {
	return {
		id: AdvocateIdSchema.parse(id),
		accountId: PubloraAccountIdSchema.parse(accountId),
		reacts: true,
		comments: true,
		reposts: true,
		about: null,
		pausedAt: null,
		createdBy: UserIdSchema.parse("jane"),
		updatedBy: UserIdSchema.parse("jane"),
		createdAt: 1,
		updatedAt: 1,
	};
}

const jane = account({ id: "jane", owner: { kind: "org" } });
const tom = account({
	id: "tom",
	keyIds: [agencyKeyId],
	owner: { kind: "member", memberId: omarId },
});
const sara = account({ id: "sara" });
const janeOnX = account({ id: "jane-x", platform: "twitter" });
const janeAdvocate = advocate("v1", "jane");

describe("buildRoster", () => {
	const accounts = [jane, tom, sara, janeOnX];
	const advocates = [janeAdvocate];

	it("lists every LinkedIn account with its advocate", () => {
		expect(buildRoster({ accounts, advocates, filters: NO_FILTERS })).toEqual([
			{ account: jane, advocate: janeAdvocate },
			{ account: tom, advocate: null },
			{ account: sara, advocate: null },
		]);
	});

	it("narrows by chosen, key and owner", () => {
		const shownIds = (filters: Partial<typeof NO_FILTERS>) =>
			buildRoster({ accounts, advocates, filters: { ...NO_FILTERS, ...filters } }).map(
				(row) => row.account.id,
			);
		expect(shownIds({ chosen: "chosen" })).toEqual(["jane"]);
		expect(shownIds({ chosen: "unchosen" })).toEqual(["tom", "sara"]);
		expect(shownIds({ key: agencyKeyId })).toEqual(["tom"]);
		expect(shownIds({ owner: "org" })).toEqual(["jane"]);
		expect(shownIds({ owner: "nobody" })).toEqual(["sara"]);
		expect(shownIds({ owner: omarId })).toEqual(["tom"]);
	});
});

describe("mayManage and listChoosableIds", () => {
	const rows = buildRoster({
		accounts: [jane, tom, sara],
		advocates: [janeAdvocate],
		filters: NO_FILTERS,
	});

	it("lets an admin manage any, a member only their own", () => {
		expect(mayManage({ isAdmin: true, userId: omarId, account: sara })).toBe(true);
		expect(mayManage({ isAdmin: false, userId: omarId, account: tom })).toBe(true);
		expect(mayManage({ isAdmin: false, userId: omarId, account: jane })).toBe(false);
		expect(mayManage({ isAdmin: false, userId: omarId, account: sara })).toBe(false);
	});

	it("chooses only the accounts shown that are no advocate yet and the user's to manage", () => {
		expect(listChoosableIds({ rows, isAdmin: true, userId: omarId })).toEqual([tom.id, sara.id]);
		expect(listChoosableIds({ rows, isAdmin: false, userId: omarId })).toEqual([tom.id]);
	});
});

describe("isLastPart", () => {
	it("keeps the only part on", () => {
		const reactsOnly = { ...janeAdvocate, comments: false, reposts: false };
		expect(isLastPart(reactsOnly, "reacts")).toBe(true);
		expect(isLastPart(reactsOnly, "comments")).toBe(false);
		expect(isLastPart(janeAdvocate, "reacts")).toBe(false);
	});
});

describe("applyAdvocateChange", () => {
	const tomAdvocate = advocate("v2", "tom");

	it("adds those chosen, once per account", () => {
		const chosen = applyAdvocateChange([janeAdvocate], {
			kind: "chosen",
			advocates: [advocate("pending:jane", "jane"), tomAdvocate],
		});
		expect(chosen).toEqual([janeAdvocate, tomAdvocate]);
	});

	it("changes one's parts, about and pause, as the app would", () => {
		const [changed] = applyAdvocateChange([tomAdvocate], {
			kind: "changed",
			id: tomAdvocate.id,
			change: { reposts: false, about: "  Head of Sales ", paused: true },
			at: 5,
		});
		expect(changed).toMatchObject({ reposts: false, about: "Head of Sales", pausedAt: 5 });

		const pausedTom = { ...tomAdvocate, about: "Sales", pausedAt: 3 };
		const [pausedAgain] = applyAdvocateChange([pausedTom], {
			kind: "changed",
			id: tomAdvocate.id,
			change: { paused: true, about: " " },
			at: 9,
		});
		expect(pausedAgain).toMatchObject({ pausedAt: 3, about: null });
	});

	it("removes one", () => {
		expect(
			applyAdvocateChange([janeAdvocate, tomAdvocate], { kind: "removed", id: janeAdvocate.id }),
		).toEqual([tomAdvocate]);
	});
});

describe("makePendingAdvocate", () => {
	it("stands in for one just chosen, every part on", () => {
		const pending = makePendingAdvocate({ accountId: tom.id, by: omarId, at: 7 });
		expect(pending).toMatchObject({
			accountId: tom.id,
			reacts: true,
			comments: true,
			reposts: true,
		});
		expect(isPendingAdvocate(pending)).toBe(true);
		expect(isPendingAdvocate(janeAdvocate)).toBe(false);
	});
});
