import {
	ContentTagIdSchema,
	IdeaGroupIdSchema,
	IdeaIdSchema,
	RefIdSchema,
	UserIdSchema,
} from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Idea, Listed, Publication } from "@/api";
import {
	askedOf,
	byDay,
	changeOf,
	EMPTY_SEED,
	linesOf,
	newOf,
	overflowOf,
	postOf,
	seedOfIdea,
	takenIn,
	toggled,
	writtenOf,
} from "@/components/content/drafts/draft";

// A moment in October 2026, in the computer's time zone, as the lists read them.
function at(day: number, hour: number): number {
	return new Date(2026, 9, day, hour).getTime();
}

// A post as the lists show it, going (or gone) out at `scheduledAt`.
function listed(id: string, scheduledAt: number | null): Listed {
	return {
		id,
		status: "scheduled",
		content: id,
		channels: [],
		scheduledAt,
		media: 0,
		createdAt: 0,
		updatedAt: 0,
		ideaId: null,
		tags: [],
	};
}

// A saved draft, "Hi" on LinkedIn, with `changes`.
function saved(changes: Partial<Publication> = {}): Publication {
	return {
		id: "p",
		status: "draft",
		content: "Hi",
		channels: ["linkedin-A"],
		scheduledAt: null,
		firstComment: null,
		media: [],
		posts: [],
		ideaId: null,
		refIds: [],
		tags: [],
		createdBy: "jane",
		...changes,
	};
}

const HIRING = { id: ContentTagIdSchema.parse("t"), name: "Hiring", createdAt: 0 };

describe("a draft", () => {
	it("reads an idea's markdown as a post's plain text", () => {
		expect(postOf("## Why we hire")).toBe("Why we hire");
		expect(postOf("- one **bad** hire")).toBe("• one bad hire");
		expect(postOf("- [x] ship it")).toBe("• ship it");
		expect(postOf("1. `ship` it")).toBe("1. ship it");
		expect(postOf("> see [the post](https://a.co)")).toBe("see the post (https://a.co)");
		expect(postOf("[https://a.co](https://a.co)")).toBe("https://a.co");
		expect(postOf("an *italic* word, and https://a.co/my_page_1")).toBe(
			"an italic word, and https://a.co/my_page_1",
		);
		expect(postOf("a\n\n![team.png](asset:a1)\n\n\nb")).toBe("a\n\nb");
		expect(postOf("a&nbsp;b")).toBe("a b");
	});

	it("starts from an idea: its text, refs, tags and the files it embeds, each once", () => {
		const idea: Idea = {
			id: IdeaIdSchema.parse("i"),
			groupId: IdeaGroupIdSchema.parse("g"),
			position: 0,
			body: "# Why we hire\n\n![t.png](asset:a1)\n- **slow**\n![t.png](asset:a1)\n![v](asset:a2)",
			createdBy: UserIdSchema.parse("jane"),
			tags: [HIRING],
			refIds: [RefIdSchema.parse("r")],
			issues: [],
			createdAt: 0,
			updatedAt: 0,
		};
		expect(seedOfIdea(idea)).toEqual({
			content: "Why we hire\n\n• slow",
			ideaId: "i",
			refIds: ["r"],
			tagIds: ["t"],
			assetIds: ["a1", "a2"],
		});
	});

	it("is made once it has text and a channel", () => {
		const written = { content: "Hi", channels: ["linkedin-A"], firstComment: "  " };
		expect(newOf(written, EMPTY_SEED, ["a1"])).toEqual({
			content: "Hi",
			channels: ["linkedin-A"],
			firstComment: null,
			ideaId: null,
			refIds: [],
			tagIds: [],
			assetIds: ["a1"],
		});
		expect(newOf({ ...written, content: "  " }, EMPTY_SEED, [])).toBeNull();
		expect(newOf({ ...written, channels: [] }, EMPTY_SEED, [])).toBeNull();
	});

	it("saves only what changed, keeping some text and a channel", () => {
		const hi = { content: "Hi", channels: ["linkedin-A"], firstComment: "" };
		expect(changeOf(saved(), { ...hi, content: "Hi!" })).toEqual({ content: "Hi!" });
		expect(changeOf(saved(), { ...hi, channels: ["linkedin-A", "twitter-B"] })).toEqual({
			channels: ["linkedin-A", "twitter-B"],
		});
		expect(changeOf(saved({ firstComment: "Link below" }), hi)).toEqual({ firstComment: "" });
		expect(changeOf(saved(), { content: "", channels: [], firstComment: "" })).toBeNull();
		expect(changeOf(saved({ channels: ["b", "a"] }), { ...hi, channels: ["a", "b"] })).toBeNull();
	});

	it("starts the composer from what is saved, or from its seed", () => {
		expect(writtenOf(saved({ firstComment: "Link below" }), EMPTY_SEED)).toEqual({
			content: "Hi",
			channels: ["linkedin-A"],
			firstComment: "Link below",
		});
		expect(writtenOf(null, { ...EMPTY_SEED, content: "From the idea" })).toEqual({
			content: "From the idea",
			channels: [],
			firstComment: "",
		});
	});

	it("checks a saved draft by its id, and a new one by all its parts", () => {
		const written = { content: "Hi", channels: ["twitter-B"], firstComment: "" };
		expect(askedOf({ saved: saved(), written, waiting: [] })).toEqual({
			publicationId: "p",
			content: "Hi",
			channels: ["twitter-B"],
			assetIds: null,
		});
		expect(askedOf({ saved: null, written, waiting: ["a1"] })).toEqual({
			publicationId: null,
			content: "Hi",
			channels: ["twitter-B"],
			assetIds: ["a1"],
		});
	});

	it("toggles a channel", () => {
		expect(toggled(["A", "B"], "B")).toEqual(["A"]);
		expect(toggled(["A"], "B")).toEqual(["A", "B"]);
	});

	it("cuts a short post's text where its platform's limit falls", () => {
		expect(overflowOf("Hiring is a team", 10)).toEqual({ within: "Hiring is ", past: "a team" });
		expect(overflowOf("Hi 👋", 4)).toEqual({ within: "Hi 👋", past: "" });
		expect(overflowOf("Hiring", null)).toEqual({ within: "Hiring", past: "" });
	});

	it("names a draft by its first line", () => {
		expect(linesOf("Hiring is a team sport.\n\nAnd a long one.\nReally.")).toEqual({
			title: "Hiring is a team sport.",
			rest: "And a long one. Really.",
		});
		expect(linesOf("   ")).toEqual({ title: "", rest: "" });
	});

	it("groups what is scheduled by the day it goes out", () => {
		const days = byDay(
			[
				listed("a", at(24, 18)),
				listed("b", at(25, 9)),
				listed("c", at(25, 13)),
				listed("d", at(27, 9)),
				listed("e", null),
			],
			at(24, 15),
		);
		expect(days.map((day) => [day.label, day.items.map((item) => item.id)])).toEqual([
			["Today", ["a"]],
			["Tomorrow", ["b", "c"]],
			[days.at(2)?.label, ["d"]],
			["No time", ["e"]],
		]);
		expect(days.at(2)?.label).not.toBe("Tomorrow");
	});

	it("names the day before as yesterday, the latest first as Published lists them", () => {
		const days = byDay(
			[listed("a", at(24, 9)), listed("b", at(23, 13)), listed("c", at(20, 9))],
			at(24, 15),
		);
		expect(days.map((day) => day.label).slice(0, 2)).toEqual(["Today", "Yesterday"]);
		expect(days.at(2)?.label).not.toBe("Yesterday");
	});

	it("takes in Publora's newer text unless the user is mid-edit", () => {
		const before = saved();
		const theirs = saved({ content: "Hi there" });
		const untouched = { content: "Hi", channels: ["linkedin-A"], firstComment: "" };
		expect(takenIn(before, untouched, before)).toBeNull();
		expect(takenIn(before, untouched, theirs)?.content).toBe("Hi there");
		expect(takenIn(before, { ...untouched, content: "Hi!" }, theirs)).toBeNull();
	});
});
