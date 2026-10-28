// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";

import { blocksOf, type Quote, quoteText, sendQuote, sourceOf, takeQuotes } from "@/agent/quote";
import { textOf } from "@/agent/reference";

const issue = { title: "#42 Collect assessments", kind: "issue", id: "i1" };

describe("a quote, as the message says it", () => {
	it("quotes each line, then where it is from as a reference", () => {
		expect(quoteText({ text: "Clef takes 64.", source: issue })).toBe(
			"> Clef takes 64.\n> — quoted from @[#42 Collect assessments](issue:i1)",
		);
	});

	it("keeps a blank line within it, drops those around it, and names a place of no item", () => {
		const source = { title: "the Runs screen", kind: null, id: null };
		expect(quoteText({ text: "\na\n\nb\n", source })).toBe(
			"> a\n>\n> b\n> — quoted from the Runs screen",
		);
	});

	it("quotes Arabic as it is", () => {
		expect(quoteText({ text: "الخبرة أهم", source: issue })).toBe(
			"> الخبرة أهم\n> — quoted from @[#42 Collect assessments](issue:i1)",
		);
	});
});

describe("where a quote is from", () => {
	it("is the nearest element marked round it, an item's or a place's", () => {
		document.body.innerHTML = `
			<main data-quote-title="the Issues screen">
				<article data-quote-title="#42 Collect" data-quote-kind="issue" data-quote-id="i1">
					<p id="inside">Clef takes 64.</p>
				</article>
				<p id="outside">A line of the screen.</p>
			</main>
			<p id="nowhere">Outside the app's screens.</p>`;
		expect(sourceOf(document.getElementById("inside")?.firstChild ?? null)).toEqual({
			title: "#42 Collect",
			kind: "issue",
			id: "i1",
		});
		expect(sourceOf(document.getElementById("outside"))).toEqual({
			title: "the Issues screen",
			kind: null,
			id: null,
		});
		expect(sourceOf(document.getElementById("nowhere"))).toBeNull();
	});
});

describe("a message as it shows once sent", () => {
	it("keeps a quote's lines apart from what was written", () => {
		expect(blocksOf("> Hi\n> — quoted from X\nWhy?")).toEqual([
			{ kind: "quote", text: "Hi\n— quoted from X" },
			{ kind: "text", text: "Why?" },
		]);
		expect(blocksOf("Look:\n> a\n>\n> b")).toEqual([
			{ kind: "text", text: "Look:" },
			{ kind: "quote", text: "a\n\nb" },
		]);
		expect(blocksOf("No quote")).toEqual([{ kind: "text", text: "No quote" }]);
	});
});

describe("the message box's text", () => {
	it("puts a quote on lines of its own, before what is typed after it", () => {
		const doc = {
			type: "doc",
			content: [
				{
					type: "paragraph",
					content: [
						{
							type: "quote",
							attrs: { text: "Clef takes 64.", title: "#42 Collect", kind: "issue", id: "i1" },
						},
						{ type: "text", text: "Why?" },
					],
				},
			],
		};
		expect(textOf(doc)).toBe("> Clef takes 64.\n> — quoted from @[#42 Collect](issue:i1)\nWhy?");
	});
});

describe("quotes on their way to the message box", () => {
	it("wait for a box, then go to the box shown", () => {
		const quote: Quote = { text: "a", source: issue };
		sendQuote(quote);
		const taken: Quote[] = [];
		const stop = takeQuotes((each) => taken.push(each));
		expect(taken).toEqual([quote]);

		sendQuote({ ...quote, text: "b" });
		expect(taken.map((each) => each.text)).toEqual(["a", "b"]);
		stop();
	});
});
