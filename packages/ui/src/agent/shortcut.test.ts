import { describe, expect, it } from "vitest";

import { isMac, isShortcut, keysOf } from "@/agent/shortcut";

// A key pressed: `key` with the modifiers named.
function press(key: string, ...held: ("meta" | "ctrl" | "alt" | "shift")[]) {
	return {
		key,
		metaKey: held.includes("meta"),
		ctrlKey: held.includes("ctrl"),
		altKey: held.includes("alt"),
		shiftKey: held.includes("shift"),
	};
}

describe("isMac", () => {
	it("knows a Mac by its user agent", () => {
		expect(isMac("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15")).toBe(
			true,
		);
		expect(isMac("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")).toBe(false);
	});
});

describe("keysOf", () => {
	it("names the shortcut's keys for the platform", () => {
		expect(keysOf(true)).toEqual(["⌘", "J"]);
		expect(keysOf(false)).toEqual(["Ctrl", "J"]);
	});
});

describe("isShortcut", () => {
	it("is ⌘J on a Mac, alone", () => {
		expect(isShortcut(press("j", "meta"), true)).toBe(true);
		expect(isShortcut(press("J", "meta"), true)).toBe(true);
		expect(isShortcut(press("j", "ctrl"), true)).toBe(false);
		expect(isShortcut(press("j", "meta", "shift"), true)).toBe(false);
		expect(isShortcut(press("k", "meta"), true)).toBe(false);
	});

	it("is Ctrl+J elsewhere, alone", () => {
		expect(isShortcut(press("j", "ctrl"), false)).toBe(true);
		expect(isShortcut(press("j", "meta"), false)).toBe(false);
		expect(isShortcut(press("j", "ctrl", "alt"), false)).toBe(false);
		expect(isShortcut(press("j"), false)).toBe(false);
	});

	it("is another letter's when given one: ⌘K, the spotlight's", () => {
		expect(isShortcut(press("k", "meta"), true, "k")).toBe(true);
		expect(isShortcut(press("k", "ctrl"), false, "k")).toBe(true);
		expect(isShortcut(press("j", "meta"), true, "k")).toBe(false);
	});

	it("is ⌘N in the agent, a new chat, and only with ⌘ (Ctrl off a Mac)", () => {
		expect(isShortcut(press("n", "meta"), true, "n")).toBe(true);
		expect(isShortcut(press("n", "ctrl"), false, "n")).toBe(true);
		expect(isShortcut(press("n"), true, "n")).toBe(false);
		expect(isShortcut(press("n", "meta", "shift"), true, "n")).toBe(false);
		expect(keysOf(true, "n")).toEqual(["⌘", "N"]);
	});
});
