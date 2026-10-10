import { describe, expect, it } from "vitest";

import { initials } from "@/initials";

describe("initials", () => {
	it.each([
		["Jane Doe", "JD"],
		["Mary Ann de la Cruz", "MC"],
		["karim-elgazar", "KE"],
		["Cher", "C"],
		["  Jane   Doe ", "JD"],
		["سارة أحمد", "سأ"],
		["", ""],
	])("reads %j as %j", (label, expected) => {
		expect(initials(label)).toBe(expected);
	});
});
