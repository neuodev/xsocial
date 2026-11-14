import { PubloraAccountIdSchema, UserIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Owner, PubloraAccount } from "@/api";
import { choosableAccounts } from "@/components/settings/publishing";

/** A LinkedIn account of the org's named `name`, owned by `owner`. */
function linkedinAccount(name: string, owner: Owner | null): PubloraAccount {
	return {
		id: PubloraAccountIdSchema.parse(`a-${name}`),
		platformId: `linkedin-${name}`,
		platform: "linkedin",
		name,
		username: null,
		pictureUrl: null,
		profileUrl: null,
		connectionStatus: "active",
		owner,
		keyIds: [],
		seenAt: 1,
		createdAt: 1,
		updatedAt: 1,
	};
}

describe("choosableAccounts", () => {
	const userId = UserIdSchema.parse("u1");
	const freeAccount = linkedinAccount("jane", null);
	const othersAccount = linkedinAccount("tom", { kind: "member", memberId: "u2" });
	const usersAccount = linkedinAccount("mo", { kind: "member", memberId: "u1" });
	const orgsAccount = linkedinAccount("acme", { kind: "org" });

	it("offers the accounts nobody owns and the user's own", () => {
		expect(
			choosableAccounts([freeAccount, othersAccount, usersAccount, orgsAccount], userId),
		).toEqual([freeAccount, usersAccount]);
	});

	it("offers none while the user is unknown", () => {
		expect(choosableAccounts([freeAccount], null)).toEqual([]);
	});
});
