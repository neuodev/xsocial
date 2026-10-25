import { TaskItem, TaskList } from "@tiptap/extension-list";
import { MarkdownManager } from "@tiptap/markdown";
import StarterKit from "@tiptap/starter-kit";
import { describe, expect, it } from "vitest";

import { AssetBlock, InlineImage } from "@/editor/asset";

// The editor's markdown reader and writer, with its blocks, as `MarkdownEditor` runs them.
const markdown = new MarkdownManager({
	extensions: [StarterKit, TaskList, TaskItem, AssetBlock, InlineImage],
});

// What `text` reads as, and is written back as.
function roundTrip(text: string): string {
	return markdown.serialize(markdown.parse(text)).trim();
}

describe("AssetBlock", () => {
	it("reads an embed on a line of its own as an asset block", () => {
		const doc = markdown.parse("Why we hire slowly\n\n![team.png](asset:0192f3a1)\n\nThe end");
		expect(doc.content?.map((block) => block.type)).toEqual(["paragraph", "asset", "paragraph"]);
		expect(doc.content?.at(1)?.attrs).toMatchObject({ src: "asset:0192f3a1", name: "team.png" });
	});

	it("reads an embed right under a line of text as a block of its own", () => {
		const doc = markdown.parse("Our office\n![](https://acme.com/office.jpg)");
		expect(doc.content?.map((block) => block.type)).toEqual(["paragraph", "asset"]);
	});

	it("writes asset blocks back as they were read", () => {
		const text =
			"# Hiring\n\n![فريق العمل.png](asset:01)\n\n![](https://acme.com/a.jpg)\n\nThe end";
		expect(roundTrip(text)).toBe(text);
	});

	it("leaves an image within a sentence as it was written", () => {
		expect(roundTrip("See ![a](asset:01) here")).toBe("See ![a](asset:01) here");
	});

	it("keeps to-dos as markdown's task lists", () => {
		expect(roundTrip("- [ ] Draft the post\n- [x] Pick the photo")).toBe(
			"- [ ] Draft the post\n- [x] Pick the photo",
		);
	});

	it("writes nothing for a placeholder still going up", () => {
		const text = markdown.serialize({
			type: "doc",
			content: [
				{ type: "paragraph", content: [{ type: "text", text: "Hi" }] },
				{ type: "asset", attrs: { src: "", name: "team.png", upload: "key" } },
			],
		});
		expect(text.trim()).toBe("Hi");
	});
});
