import type { Referable } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import { choicesFor, foundChoice, pageChoices, sectionsOf } from "@/agent/choices";

const page = { name: "page", detail: "Jane Doe | LinkedIn" };
const idea: Referable = { kind: "idea", id: "i1", title: "Why we hire slowly", detail: "Hiring" };
const post: Referable = {
	kind: "publication",
	id: "g1",
	title: "Hiring is a team sport.",
	detail: "Draft",
};

describe("what @ offers", () => {
	it("offers the page by what it is now, while its name starts with what was typed", () => {
		expect(pageChoices([page], "pa")).toEqual([
			{
				reference: { kind: "page", id: "page", title: "Jane Doe | LinkedIn" },
				detail: null,
				section: "This tab",
			},
		]);
		expect(pageChoices([{ name: "page", detail: null }], "").at(0)?.reference.title).toBe("@page");
		expect(pageChoices([page], "hiring")).toEqual([]);
	});

	it("offers the ideas and posts found, each in its section", () => {
		expect(foundChoice(idea).section).toBe("Ideas");
		expect(foundChoice(post)).toEqual({
			reference: { kind: "publication", id: "g1", title: "Hiring is a team sport." },
			detail: "Draft",
			section: "Posts",
		});
	});

	it("puts the page first, then what the app found", async () => {
		const choices = await choicesFor({
			offered: [page],
			query: "",
			search: async () => [idea, post],
			report: () => undefined,
		});
		expect(choices.map((choice) => choice.reference.id)).toEqual(["page", "i1", "g1"]);
	});

	it("says why a search failed, and still offers the page", async () => {
		const reported: string[] = [];
		const choices = await choicesFor({
			offered: [page],
			query: "",
			search: async () => {
				throw new Error("The API could not be reached.");
			},
			report: (error) => reported.push(error),
		});
		expect(choices.map((choice) => choice.reference.id)).toEqual(["page"]);
		expect(reported).toEqual(["The API could not be reached."]);
	});

	it("offers a lead, a library file, a setting and a part of the strategy in their sections", () => {
		const found: Referable[] = [
			{ kind: "lead", id: "l1", title: "Jane Doe", detail: "Founder at Acme" },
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

	it("groups the choices by section, each keeping its place in the list", () => {
		const choices = [foundChoice(idea), foundChoice(post), foundChoice({ ...idea, id: "i2" })];
		expect(
			sectionsOf(choices).map(({ section, entries }) => [section, entries.map(({ at }) => at)]),
		).toEqual([
			["Ideas", [0, 2]],
			["Posts", [1]],
		]);
	});
});
