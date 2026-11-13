import { UserIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Member, Owner } from "@/api";
import { optionOf, ownerOf, ownerOptions } from "@/components/content/owner";

describe("whose a channel is", () => {
	it("offers nobody, the org, then each member", () => {
		const members: Member[] = [
			{
				userId: UserIdSchema.parse("u1"),
				email: "jane@acme.com",
				name: "Jane Doe",
				pictureAt: null,
				role: "admin",
				createdAt: 0,
			},
		];
		expect(ownerOptions(members).map((option) => option.label)).toEqual([
			"Nobody yet",
			"The org",
			"Jane Doe",
		]);
	});

	it("reads an owner as the menu's value and back", () => {
		const owners: (Owner | null)[] = [null, { kind: "org" }, { kind: "member", memberId: "u1" }];
		for (const owner of owners) {
			expect(ownerOf(optionOf(owner))).toEqual(owner);
		}
	});
});
