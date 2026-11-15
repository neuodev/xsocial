import {
	AdvocateIdSchema,
	BoostPartIdSchema,
	PubloraAccountIdSchema,
	UserIdSchema,
} from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Advocate, BoostPart, PubloraAccount } from "@/api";
import {
	applyBoostChange,
	describePartStanding,
	findAdvocateAccount,
	isPendingPart,
	labelPart,
	nameAdvocate,
} from "@/components/content/drafts/boosting";

const tomAdvocateId = AdvocateIdSchema.parse("v1");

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

describe("applyBoostChange", () => {
	it("cancels a waiting part in its place", () => {
		const [cancelled] = applyBoostChange([tomLike("scheduled")], {
			kind: "cancelled",
			id: tomLike("scheduled").id,
		});
		expect(cancelled?.status).toBe("cancelled");
	});

	it("keeps a failed part, and adds its retry due at once", () => {
		const parts = applyBoostChange([tomLike("failed")], {
			kind: "retried",
			id: tomLike("failed").id,
			at: 9,
		});
		expect(parts.map((part) => part.status)).toEqual(["failed", "scheduled"]);
		const retried = parts.at(1);
		expect(retried?.dueAt).toBe(9);
		expect(retried === undefined ? false : isPendingPart(retried)).toBe(true);
		expect(isPendingPart(tomLike("failed"))).toBe(false);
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
		id: tomAdvocateId,
		accountId: tomAccount.id,
		reacts: true,
		comments: true,
		reposts: false,
		about: null,
		pausedAt: null,
		createdBy: UserIdSchema.parse("jane"),
		updatedBy: UserIdSchema.parse("jane"),
		createdAt: 1,
		updatedAt: 1,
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
