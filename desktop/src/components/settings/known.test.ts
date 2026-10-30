import { describe, expect, it } from "vitest";

import type { Knowledge } from "@/api";
import { changed, newLink, pending } from "@/components/settings/known";
import type { Loaded } from "@/hooks/command";

const about = newLink({ url: "https://jane.example/about", id: "1", now: 5 });
const talk = { ...newLink({ url: "https://jane.example/talk", id: "2", now: 5 }), id: "talk" };

const knowledge: Loaded<Knowledge> = {
	state: "ready",
	data: {
		instructions: null,
		folders: [{ path: "/Users/jane/Notes", found: true, files: 12 }],
		files: [{ name: "cv.pdf", size: 2048 }],
		links: [talk],
	},
};

// What a change leaves shown, loaded.
function data(shown: Loaded<Knowledge>): Knowledge {
	if (shown.state !== "ready") throw new Error("what Xsocial knows should stay loaded");
	return shown.data;
}

describe("newLink", () => {
	it("shows by its trimmed address, with no title, pending until the app answers", () => {
		const link = newLink({ url: " https://jane.example ", id: "1", now: 5 });
		expect(link).toMatchObject({ id: "new-1", url: "https://jane.example", title: null });
		expect(pending(link)).toBe(true);
		expect(pending(talk)).toBe(false);
	});
});

describe("changed", () => {
	it("removes a folder, a file or a link", () => {
		expect(
			data(changed(knowledge, { kind: "remove-folder", path: "/Users/jane/Notes" })).folders,
		).toEqual([]);
		expect(data(changed(knowledge, { kind: "remove-file", name: "cv.pdf" })).files).toEqual([]);
		expect(data(changed(knowledge, { kind: "remove-link", id: "talk" })).links).toEqual([]);
	});

	it("adds a link last", () => {
		expect(data(changed(knowledge, { kind: "add-link", link: about })).links).toEqual([
			talk,
			about,
		]);
	});

	it("adds it once, when the fresh answer holds its address already", () => {
		const once = changed(knowledge, { kind: "add-link", link: about });
		expect(changed(once, { kind: "add-link", link: { ...about, id: "about" } })).toEqual(once);
	});

	it("leaves it alone while it loads", () => {
		expect(changed({ state: "loading" }, { kind: "remove-file", name: "cv.pdf" })).toEqual({
			state: "loading",
		});
	});
});
