import { UserIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Member } from "@/api";
import { memberOf, nameOf, ordered } from "@/components/issues/people";

function member(userId: string, name: string): Member {
	const email = `${userId}@acme.com`;
	return {
		userId: UserIdSchema.parse(userId),
		email,
		name,
		pictureAt: null,
		role: "member",
		createdAt: 1,
	};
}

const jane = member("u1", "Jane Doe");
const omar = member("u2", "Omar Ali");
const lina = member("u3", "Lina");

describe("nameOf", () => {
	it("names a member by the name they gave, and one who left as someone", () => {
		expect(nameOf(jane)).toBe("Jane Doe");
		expect(nameOf(null)).toBe("someone");
	});
});

describe("memberOf", () => {
	it("finds an assignee among the members, and none who left", () => {
		expect(memberOf([jane, omar], "u2")).toBe(omar);
		expect(memberOf([jane, omar], "gone")).toBeNull();
		expect(memberOf([jane, omar], null)).toBeNull();
	});
});

describe("ordered", () => {
	it("puts the member asking first, the rest by name", () => {
		expect(ordered([jane, omar, lina], UserIdSchema.parse("u2"))).toEqual([omar, jane, lina]);
		expect(ordered([omar, jane], null)).toEqual([jane, omar]);
	});
});
