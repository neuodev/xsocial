import type { Referable, ReferableKind } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import {
	type Choice,
	choicesFor,
	foundChoice,
	keyOf,
	pageChoices,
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

// The app's search, answering ideas and posts searching everywhere, and only leads in Leads;
// each search it was asked for kept in `asked`.
function searching(asked: { query: string; kind: ReferableKind | null }[]) {
	return async (search: { query: string; kind: ReferableKind | null }) => {
		asked.push(search);
		if (search.kind === "lead") return [lead];
		return [idea, post];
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

	it("offers the kinds whose name starts with what was typed, every one for nothing", () => {
		expect(scopeChoices("")).toHaveLength(8);
		expect(keysOf(scopeChoices("lea"))).toEqual(["scope:lead"]);
		expect(keysOf(scopeChoices("st"))).toEqual(["scope:strategy"]);
		expect(scopeChoices("s")).toEqual([]);
		expect(scopeChoices("hiring")).toEqual([]);
	});

	it("puts the page first, then what the app found, then the kinds to search in", async () => {
		const asked: { query: string; kind: ReferableKind | null }[] = [];
		const choices = await choicesFor({
			offered: [page],
			query: "",
			search: searching(asked),
			report: () => undefined,
		});
		expect(keysOf(choices).slice(0, 4)).toEqual([
			"page:page",
			"idea:i1",
			"publication:g1",
			"scope:idea",
		]);
		expect(asked).toEqual([{ query: "", kind: null }]);
	});

	it("puts a kind whose name was started first, so Enter searches in it", async () => {
		const choices = await choicesFor({
			offered: [page],
			query: "lea",
			search: searching([]),
			report: () => undefined,
		});
		expect(keysOf(choices)).toEqual(["scope:lead", "idea:i1", "publication:g1"]);
	});

	it("searches in one kind alone, without the page or the kinds", async () => {
		const asked: { query: string; kind: ReferableKind | null }[] = [];
		const choices = await choicesFor({
			offered: [page],
			query: "leads jane",
			search: searching(asked),
			report: () => undefined,
		});
		expect(keysOf(choices)).toEqual(["lead:l1"]);
		expect(asked).toEqual([{ query: "jane", kind: "lead" }]);
	});

	it("says why a search failed, and still offers the page and the kinds", async () => {
		const reported: string[] = [];
		const choices = await choicesFor({
			offered: [page],
			query: "",
			search: async () => {
				throw new Error("The API could not be reached.");
			},
			report: (error) => reported.push(error),
		});
		expect(keysOf(choices).slice(0, 2)).toEqual(["page:page", "scope:idea"]);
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
