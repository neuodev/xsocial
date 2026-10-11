import { describe, expect, it } from "vitest";

import { DEFAULTS, settingsFrom } from "@/settings";

describe("settingsFrom", () => {
	it.each([
		["nothing saved yet", undefined, DEFAULTS],
		["what was saved", { autoAdd: true }, { autoAdd: true }],
		["a value of the wrong type", { autoAdd: "yes" }, DEFAULTS],
		["a setting this version does not know", { autoAdd: true, other: 1 }, DEFAULTS],
	])("reads %s", (_, stored, expected) => {
		expect(settingsFrom(stored)).toEqual(expected);
	});
});
