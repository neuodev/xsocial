import { describe, expect, it } from "vitest";

import type { Member } from "@/api";
import { memberOf, nameOf, ordered } from "@/components/issues/people";

function member(userId: string, email: string): Member {
	// Named as a new account is: its email's part before the @.
	const name = email.split("@").at(0) ?? email;
	return { userId, email, name, pictureAt: null, role: "member", createdAt: 1 };
}

const jane = member("u1", "jane@acme.com");
const omar = member("u2", "omar@acme.com");
const lina = member("u3", "lina@acme.com");

describe("nameOf", () => {
	it("names a member by their email's part before the @", () => {
		expect(nameOf("jane@acme.com")).toBe("jane");
		expect(nameOf("omar.ali@acme.com")).toBe("omar.ali");
		expect(nameOf("nobody")).toBe("nobody");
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
		expect(ordered([jane, omar, lina], "u2")).toEqual([omar, jane, lina]);
		expect(ordered([omar, jane], null)).toEqual([jane, omar]);
	});
});
