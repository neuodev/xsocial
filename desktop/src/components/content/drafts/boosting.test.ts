import {
	AdvocateIdSchema,
	BoostPartIdSchema,
	PubloraAccountIdSchema,
	UserIdSchema,
} from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Advocate, Boost, BoostChoice, BoostPart, BoostSkip, PubloraAccount } from "@/api";
import {
	applyBoostChange,
	describePartStanding,
	findAdvocateAccount,
	isPendingPart,
	labelPart,
	listBoostingAdvocates,
	listCommittedParts,
	nameAdvocate,
	summarizeBoost,
	toggleAdvocate,
	toggleSkip,
} from "@/components/content/drafts/boosting";

const tomAdvocateId = AdvocateIdSchema.parse("v1");
const saraAdvocateId = AdvocateIdSchema.parse("v2");

/** Tom's like on Jane's post, in `status`, due at 5. */
function tomLike(status: BoostPart["status"]): BoostPart {
	return {
		id: BoostPartIdSchema.parse("b1"),
		advocateId: tomAdvocateId,
		publicationId: "g1",
		channel: "linkedin-jane",
		part: "reaction",
		reaction: "like",
		dueAt: 5,
		status,
		account: null,
		error: status === "failed" ? "Publora is down" : null,
		createdAt: 1,
		updatedAt: 1,
	};
}

/** A boost, boosted and leaving nothing out, of `parts`. */
function boostOf(parts: BoostPart[]): Boost {
	return { boosted: true, skips: [], parts };
}

/** An advocate, `id`, committing to the parts `commitments` turns on (all but comments). */
function advocateOf(
	id: Advocate["id"],
	commitments: Partial<Pick<Advocate, "reacts" | "comments" | "reposts" | "pausedAt">>,
): Advocate {
	return {
		id,
		accountId: PubloraAccountIdSchema.parse(`a-${id}`),
		reacts: true,
		comments: false,
		reposts: true,
		about: null,
		pausedAt: null,
		createdBy: UserIdSchema.parse("jane"),
		updatedBy: UserIdSchema.parse("jane"),
		createdAt: 1,
		updatedAt: 1,
		...commitments,
	};
}

const boostedChoice: BoostChoice = { boosted: true, skips: [] };

describe("applyBoostChange", () => {
	it("cancels a waiting part in its place, and leaves it out from then on", () => {
		const boost = applyBoostChange(boostOf([tomLike("scheduled")]), {
			kind: "cancelled",
			id: tomLike("scheduled").id,
		});
		expect(boost.parts.at(0)?.status).toBe("cancelled");
		expect(boost.skips).toEqual([{ advocateId: tomAdvocateId, part: "reaction" }]);
	});

	it("keeps a failed part, and adds its retry due at once", () => {
		const boost = applyBoostChange(boostOf([tomLike("failed")]), {
			kind: "retried",
			id: tomLike("failed").id,
			at: 9,
		});
		expect(boost.parts.map((part) => part.status)).toEqual(["failed", "scheduled"]);
		const retried = boost.parts.at(1);
		expect(retried?.dueAt).toBe(9);
		expect(retried === undefined ? false : isPendingPart(retried)).toBe(true);
		expect(isPendingPart(tomLike("failed"))).toBe(false);
	});

	it("cancels the waiting parts a choice leaves out, or all once turned off", () => {
		const skippingTomLike = applyBoostChange(boostOf([tomLike("scheduled"), tomLike("done")]), {
			kind: "chosen",
			choice: { boosted: true, skips: [{ advocateId: tomAdvocateId, part: "reaction" }] },
		});
		expect(skippingTomLike.parts.map((part) => part.status)).toEqual(["cancelled", "done"]);
		const turnedOff = applyBoostChange(boostOf([tomLike("scheduled")]), {
			kind: "chosen",
			choice: { boosted: false, skips: [] },
		});
		expect(turnedOff.boosted).toBe(false);
		expect(turnedOff.parts.at(0)?.status).toBe("cancelled");
	});
});

describe("choosing a boost", () => {
	const tom = advocateOf(tomAdvocateId, { reposts: false });
	const sara = advocateOf(saraAdvocateId, {});

	it("lists what each commits to, and leaves the paused out", () => {
		expect(listCommittedParts(sara)).toEqual(["reaction", "repost"]);
		expect(listCommittedParts(advocateOf(saraAdvocateId, { comments: true }))).toEqual([
			"reaction",
			"repost",
			"comment",
		]);
		const pausedSara = advocateOf(saraAdvocateId, { pausedAt: 3 });
		expect(listBoostingAdvocates([tom, pausedSara])).toEqual([tom]);
	});

	it("leaves one part out and takes it back", () => {
		const saraRepost: BoostSkip = { advocateId: saraAdvocateId, part: "repost" };
		const withoutRepost = toggleSkip(boostedChoice, saraRepost);
		expect(withoutRepost.skips).toEqual([saraRepost]);
		expect(toggleSkip(withoutRepost, saraRepost)).toEqual(boostedChoice);
	});

	it("leaves an advocate out whole while any part goes, else takes them all back", () => {
		const withoutSara = toggleAdvocate(boostedChoice, sara);
		expect(withoutSara.skips).toEqual([
			{ advocateId: saraAdvocateId, part: "reaction" },
			{ advocateId: saraAdvocateId, part: "repost" },
		]);
		expect(toggleAdvocate(withoutSara, sara)).toEqual(boostedChoice);
		const withoutSaraRepost = toggleSkip(boostedChoice, {
			advocateId: saraAdvocateId,
			part: "repost",
		});
		expect(toggleAdvocate(withoutSaraRepost, sara)).toEqual(withoutSara);
	});

	it("sums a boost up in one line", () => {
		expect(summarizeBoost({ choice: boostedChoice, advocates: [tom, sara] })).toBe(
			"2 advocates · 2 likes · 1 repost",
		);
		expect(summarizeBoost({ choice: { ...boostedChoice, boosted: false }, advocates: [tom] })).toBe(
			"Off",
		);
		expect(summarizeBoost({ choice: toggleAdvocate(boostedChoice, tom), advocates: [tom] })).toBe(
			"No advocates",
		);
		const pausedSara = advocateOf(saraAdvocateId, { pausedAt: 3 });
		expect(summarizeBoost({ choice: boostedChoice, advocates: [pausedSara] })).toBe(
			"No advocates: 1 paused",
		);
	});
});

describe("labelPart and describePartStanding", () => {
	it("names a part and says where it stands", () => {
		expect(labelPart(tomLike("done"))).toBe("Like");
		expect(describePartStanding(tomLike("done"))).toBe("Sent");
		expect(describePartStanding(tomLike("failed"))).toBe("Failed: Publora is down");
		expect(describePartStanding(tomLike("cancelled"))).toBe("Cancelled");
		expect(describePartStanding(tomLike("scheduled")).startsWith("Due ")).toBe(true);
	});
});

describe("nameAdvocate", () => {
	const tomAccount: PubloraAccount = {
		id: PubloraAccountIdSchema.parse("a1"),
		platformId: "linkedin-tom",
		platform: "linkedin",
		name: "Tom Reed",
		username: "tom",
		pictureUrl: null,
		profileUrl: null,
		connectionStatus: "active",
		owner: null,
		keyIds: [],
		seenAt: 1,
		createdAt: 1,
		updatedAt: 1,
	};
	const tomAdvocate: Advocate = {
		...advocateOf(tomAdvocateId, { comments: true, reposts: false }),
		accountId: tomAccount.id,
	};

	it("finds an advocate's account and names them by it, or says one is gone", () => {
		const tomAdvocateAccount = findAdvocateAccount({
			advocateId: tomAdvocateId,
			advocates: [tomAdvocate],
			accounts: [tomAccount],
		});
		expect(nameAdvocate(tomAdvocateAccount)).toBe("Tom Reed");
		const removedAdvocateAccount = findAdvocateAccount({
			advocateId: AdvocateIdSchema.parse("v9"),
			advocates: [tomAdvocate],
			accounts: [tomAccount],
		});
		expect(removedAdvocateAccount).toBeNull();
		expect(nameAdvocate(removedAdvocateAccount)).toBe("An advocate");
	});
});
