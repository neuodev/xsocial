import { describe, expect, it } from "vitest";

import { referencing } from "@/agent/ask";
import {
	attachmentsOf,
	docOf,
	markerOf,
	mentionsOf,
	partsOf,
	plainOf,
	referencesOf,
	textOf,
	titleOf,
} from "@/agent/reference";

const idea = { kind: "idea", id: "i1", title: "Why we hire slowly" };

describe("a reference's marker", () => {
	it("keeps its title, kind and id", () => {
		expect(markerOf(idea)).toBe("@[Why we hire slowly](idea:i1)");
	});

	it("escapes what would end its title, and keeps it on one line", () => {
		expect(markerOf({ ...idea, title: "Hire [slowly] \\ now" })).toBe(
			"@[Hire [slowly\\] \\\\ now](idea:i1)",
		);
		expect(markerOf({ ...idea, title: "Two\nlines" })).toBe("@[Two lines](idea:i1)");
	});

	it("reads back as the reference it was made from, whatever its title holds", () => {
		for (const title of ["Why we hire slowly", "Hire [slowly] \\ now", "نوظف ببطء"]) {
			expect(partsOf(markerOf({ ...idea, title }))).toEqual([
				{ type: "reference", reference: { ...idea, title } },
			]);
		}
	});
});

describe("a message's parts", () => {
	it("splits what was written from the references in it, in order", () => {
		expect(partsOf("Compare @[A](publication:g1) and @[B](publication:g2)")).toEqual([
			{ type: "text", text: "Compare " },
			{ type: "reference", reference: { kind: "publication", id: "g1", title: "A" } },
			{ type: "text", text: " and " },
			{ type: "reference", reference: { kind: "publication", id: "g2", title: "B" } },
		]);
	});

	it("leaves what only looks like a marker as text", () => {
		for (const text of ["mail me@[x] now", "@[x](Idea:i1)", "@[x](idea:a b)", "@[x](idea:)"]) {
			expect(partsOf(text)).toEqual([{ type: "text", text }]);
		}
		expect(partsOf("")).toEqual([]);
	});

	it("names each reference once, and what the app reads of them", () => {
		const text = "@[A](idea:i1) vs @[B](publication:g1) on @[Jane](page:page), then @[A](idea:i1)";
		expect(referencesOf(text).map((reference) => reference.id)).toEqual(["i1", "g1", "page"]);
		expect(attachmentsOf(text)).toEqual([
			{ kind: "idea", id: "i1" },
			{ kind: "publication", id: "g1" },
		]);
		expect(mentionsOf(text)).toEqual(["page"]);
	});
});

describe("the message box's document", () => {
	it("draws a draft's references as nodes, its lines as line breaks", () => {
		expect(docOf("@[A](idea:i1) see\nthis")).toEqual({
			type: "doc",
			content: [
				{
					type: "paragraph",
					content: [
						{ type: "reference", attrs: { kind: "idea", id: "i1", title: "A" } },
						{ type: "text", text: " see" },
						{ type: "hardBreak" },
						{ type: "text", text: "this" },
					],
				},
			],
		});
		expect(docOf("")).toEqual({ type: "doc", content: [{ type: "paragraph" }] });
	});

	it("gives back the text it was made from", () => {
		for (const text of ["@[A](idea:i1) see\nthis", "Hi", "", "@[Jane | LinkedIn](page:page)"]) {
			expect(textOf(docOf(text))).toBe(text);
		}
	});

	it("reads a pasted text's paragraphs as lines", () => {
		const pasted = {
			type: "doc",
			content: [
				{ type: "paragraph", content: [{ type: "text", text: "Hi" }] },
				{ type: "paragraph" },
				{ type: "paragraph", content: [{ type: "text", text: "there" }] },
			],
		};
		expect(textOf(pasted)).toBe("Hi\n\nthere");
	});
});

describe("a reference's title", () => {
	it("is the first line with words", () => {
		expect(titleOf("\n\nHiring is a team sport.\nAnd…", "Untitled post")).toBe(
			"Hiring is a team sport.",
		);
		expect(titleOf("  ", "Untitled post")).toBe("Untitled post");
	});

	it("is cut at a word past 60 characters", () => {
		const long = "Hiring slowly is the one habit that saved our team from three bad years";
		expect(titleOf(long, "Untitled")).toBe(
			"Hiring slowly is the one habit that saved our team from…",
		);
		expect(titleOf("a".repeat(80), "Untitled")).toBe(`${"a".repeat(60)}…`);
	});

	it("reads an idea's markdown as plain lines, its files left out", () => {
		expect(plainOf("# Why we hire\n![team.png](asset:a1)\n- **slowly**")).toBe(
			"Why we hire\n\nslowly",
		);
		expect(titleOf(plainOf("![team.png](asset:a1)"), "Untitled idea")).toBe("Untitled idea");
	});
});

describe("a draft about something", () => {
	it("starts with its chip", () => {
		expect(referencing(idea, "Let's draft a post from this idea.")).toBe(
			"@[Why we hire slowly](idea:i1) Let's draft a post from this idea.",
		);
	});
});
