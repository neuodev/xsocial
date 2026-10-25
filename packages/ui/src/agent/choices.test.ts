import type { Referable } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import {
	type Choice,
	choicesFor,
	foundChoice,
	keyOf,
	pageChoices,
	type Search,
	scopeChoices,
	sectionsOf,
	typedOf,
} from "@/agent/choices";

const page = { name: "page", detail: "Jane Doe | LinkedIn" };
const idea: Referable = { kind: "idea", id: "i1", title: "Why we hire slowly", detail: "Hiring" };
const post: Referable = {
	kind: "publication",
	id: "g1",
	title: "Hiring is a team sport.",
	detail: "Draft",
};
const lead: Referable = { kind: "lead", id: "l1", title: "Jane Doe", detail: "Founder at Acme" };

type Asked = Parameters<Search>[0];

// The app's search, answering ideas and posts searching everywhere, one page; and in Leads, a
// page holding one lead, then a last page holding another; each search asked kept in `asked`.
function searching(asked: Asked[]): Search {
	return async (search) => {
		asked.push(search);
		if (search.kind !== "lead") return { found: [idea, post], next: null };
		if (search.from === null) return { found: [lead], next: "l2" };
		return { found: [{ ...lead, id: "l2", title: "Jane Roe" }], next: null };
	};
}

function keysOf(choices: Choice[]): string[] {
	return choices.map(keyOf);
}

describe("what @ offers", () => {
	it("offers the page by what it is now, while its name starts with what was typed", () => {
		expect(pageChoices([page], "pa")).toEqual([
			{
				kind: "reference",
				reference: { kind: "page", id: "page", title: "Jane Doe | LinkedIn" },
				detail: null,
				section: "This tab",
			},
		]);
		expect(keysOf(pageChoices([{ name: "page", detail: null }], ""))).toEqual(["page:page"]);
		expect(pageChoices([page], "hiring")).toEqual([]);
	});

	it("offers what the app found, each in its kind's section", () => {
		expect(foundChoice(idea).section).toBe("Ideas");
		expect(foundChoice(post)).toEqual({
			kind: "reference",
			reference: { kind: "publication", id: "g1", title: "Hiring is a team sport." },
			detail: "Draft",
			section: "Posts",
		});
		const found: Referable[] = [
			lead,
			{ kind: "asset", id: "a1", title: "team.png", detail: "content" },
			{ kind: "setting", id: "instructions", title: "My instructions", detail: "Setting" },
			{ kind: "strategy", id: "voice.tone", title: "Voice › Tone", detail: "Strategy" },
		];
		expect(found.map((one) => foundChoice(one).section)).toEqual([
			"Leads",
			"Library",
			"Settings",
			"Strategy",
		]);
	});

	it("reads a kind's name and a space first as searching in that kind alone", () => {
		expect(typedOf("leads jane")).toMatchObject({ scope: { kind: "lead" }, words: "jane" });
		expect(typedOf("Settings ")).toMatchObject({ scope: { kind: "setting" }, words: "" });
		expect(typedOf("file deck")).toMatchObject({ scope: { kind: "asset" }, words: "deck" });
		expect(typedOf("leads")).toEqual({ scope: null, words: "leads" });
		expect(typedOf("hiring plan")).toEqual({ scope: null, words: "hiring plan" });
	});

	it("offers the kinds whose name starts with what was typed, from its first letter", () => {
		expect(scopeChoices("")).toHaveLength(8);
		expect(keysOf(scopeChoices("s"))).toEqual(["scope:setting", "scope:strategy"]);
		expect(keysOf(scopeChoices("lea"))).toEqual(["scope:lead"]);
		expect(keysOf(scopeChoices("st"))).toEqual(["scope:strategy"]);
		expect(scopeChoices("hiring")).toEqual([]);
	});

	it("offers the page and every kind at once, then what the app finds as more", async () => {
		const asked: Asked[] = [];
		const offer = await choicesFor({
			offered: [page],
			query: "",
			search: searching(asked),
			report: () => undefined,
		});
		expect(keysOf(offer.choices).slice(0, 2)).toEqual(["page:page", "scope:idea"]);
		expect(offer.choices).toHaveLength(9);
		expect(asked).toEqual([], "nothing asked of the app yet");

		const found = await offer.more?.();
		expect(found === undefined ? null : keysOf(found.choices)).toEqual([
			"idea:i1",
			"publication:g1",
		]);
		expect(found?.more).toBeNull();
		expect(asked).toEqual([{ query: "", kind: null, from: null }]);
	});

	it("puts a kind whose name was started first, so Enter searches in it", async () => {
		const offer = await choicesFor({
			offered: [page],
			query: "lea",
			search: searching([]),
			report: () => undefined,
		});
		const found = await offer.more?.();
		expect(keysOf(offer.choices)).toEqual(["scope:lead"]);
		expect(found === undefined ? null : keysOf(found.choices)).toEqual([
			"idea:i1",
			"publication:g1",
		]);
	});

	it("searches in one kind alone, a page at a time, without the page or the kinds", async () => {
		const asked: Asked[] = [];
		const first = await choicesFor({
			offered: [page],
			query: "leads jane",
			search: searching(asked),
			report: () => undefined,
		});
		const second = await first.more?.();

		expect(keysOf(first.choices)).toEqual(["lead:l1"]);
		expect(second === undefined ? null : keysOf(second.choices)).toEqual(["lead:l2"]);
		expect(second?.more).toBeNull();
		expect(asked).toEqual([
			{ query: "jane", kind: "lead", from: null },
			{ query: "jane", kind: "lead", from: "l2" },
		]);
	});

	it("says why a search failed, and still offers the page and the kinds", async () => {
		const reported: string[] = [];
		const offer = await choicesFor({
			offered: [page],
			query: "",
			search: async () => {
				throw new Error("The API could not be reached.");
			},
			report: (error) => reported.push(error),
		});
		const found = await offer.more?.();
		expect(keysOf(offer.choices).slice(0, 2)).toEqual(["page:page", "scope:idea"]);
		expect(found?.choices).toEqual([]);
		expect(reported).toEqual(["The API could not be reached."]);
	});

	it("groups the choices by section, each where its first choice is", () => {
		const choices = [
			...scopeChoices("lea"),
			foundChoice(idea),
			foundChoice(post),
			foundChoice({ ...idea, id: "i2" }),
		];
		expect(
			sectionsOf(choices).map(({ section, entries }) => [section, entries.map(({ at }) => at)]),
		).toEqual([
			["Search in", [0]],
			["Ideas", [1, 3]],
			["Posts", [2]],
		]);
	});
});
