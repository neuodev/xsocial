import { ContentTagIdSchema, IdeaGroupIdSchema, IdeaIdSchema, UserIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Idea, IdeaGroup } from "@/api";
import {
	arranged,
	creatable,
	landing,
	matching,
	ordered,
	pendingGroup,
	pendingIdea,
	plain,
	preview,
	regrouped,
	summary,
	toggled,
} from "@/components/content/board";

/** An idea named `id` in `groupId`, its body its id, untagged, made at time 0. */
function idea(id: string, groupId = "g"): Idea {
	return {
		id: IdeaIdSchema.parse(id),
		groupId: IdeaGroupIdSchema.parse(groupId),
		position: 0,
		body: id,
		createdBy: UserIdSchema.parse("u"),
		tags: [],
		refIds: [],
		issues: [],
		createdAt: 0,
		updatedAt: 0,
	};
}

/** A group named `id`, holding no ideas, made at time 0. */
function group(id: string): IdeaGroup {
	return { id: IdeaGroupIdSchema.parse(id), name: id, position: 0, ideas: 0, createdAt: 0 };
}

/** The ids of ideas or groups, in order, to compare in one line: [a, b] → ["a", "b"]. */
const ids = (ideas: { id: string }[]) => ideas.map((each) => each.id);

describe("landing", () => {
	it("takes the place of the card dropped on", () => {
		const groupId = IdeaGroupIdSchema.parse("b");
		expect(landing({ type: "idea", groupId, index: 2 })).toEqual({ groupId: "b", index: 2 });
	});

	it("goes to the bottom of a column dropped on itself", () => {
		const groupId = IdeaGroupIdSchema.parse("c");
		expect(landing({ type: "group", groupId, count: 4 })).toEqual({ groupId: "c", index: 4 });
	});
});

describe("arranged", () => {
	/** Column g, holding a b c. */
	const abc = ["a", "b", "c"].map((id) => idea(id));
	/** The idea moving. */
	const b = idea("b");

	it("shows a column as loaded with nothing moving", () => {
		expect(ids(arranged(abc, "g", null))).toEqual(["a", "b", "c"]);
	});

	it("moves an idea within its column", () => {
		expect(ids(arranged(abc, "g", { idea: b, groupId: "g", index: 0 }))).toEqual(["b", "a", "c"]);
	});

	it("takes an idea out of the column it leaves", () => {
		expect(ids(arranged(abc, "g", { idea: b, groupId: "h", index: 0 }))).toEqual(["a", "c"]);
	});

	it("puts it into the column it goes to, at the bottom past the end", () => {
		const ac = ["a", "c"].map((id) => idea(id, "h"));
		expect(ids(arranged(ac, "h", { idea: b, groupId: "h", index: 1 }))).toEqual(["a", "b", "c"]);
		expect(ids(arranged(ac, "h", { idea: b, groupId: "h", index: 9 }))).toEqual(["a", "c", "b"]);
	});

	it("changes nothing once the app's new order is back", () => {
		const back = ["b", "a", "c"].map((id) => idea(id));
		expect(ids(arranged(back, "g", { idea: b, groupId: "g", index: 0 }))).toEqual(["b", "a", "c"]);
	});
});

describe("ordered", () => {
	/** The groups a b c, as loaded. */
	const groups = ["a", "b", "c"].map(group);

	it("shows the groups as loaded with no new order", () => {
		expect(ids(ordered(groups, null))).toEqual(["a", "b", "c"]);
	});

	it("shows a new order while it is saved, any group left out after", () => {
		expect(ids(ordered(groups, ["c", "a", "b"]))).toEqual(["c", "a", "b"]);
		expect(ids(ordered(groups, ["b", "a"]))).toEqual(["b", "a", "c"]);
	});
});

describe("matching and creatable", () => {
	/** The tags Hiring and Pricing, each its name as its id. */
	const tags = ["Hiring", "Pricing"].map((name) => ({
		id: ContentTagIdSchema.parse(name),
		name,
		createdAt: 0,
	}));
	/** The names of the tags found, in order. */
	const names = (found: { name: string }[]) => found.map((tag) => tag.name);

	it("finds the tags holding what was typed, whatever its case", () => {
		expect(names(matching(tags, ""))).toEqual(["Hiring", "Pricing"]);
		expect(names(matching(tags, "ri"))).toEqual(["Hiring", "Pricing"]);
		expect(names(matching(tags, " HIR "))).toEqual(["Hiring"]);
	});

	it("offers to create a name no tag has", () => {
		expect(creatable(tags, " Founders ")).toBe("Founders");
		expect(creatable(tags, "hiring")).toBeNull();
		expect(creatable(tags, "  ")).toBeNull();
	});
});

describe("summary", () => {
	it("names a card by its title, as it reads", () => {
		expect(summary("# Why we hire slowly\n- one bad hire")).toBe("Why we hire slowly");
		expect(summary("  Pricing  ")).toBe("Pricing");
	});
});

describe("preview and plain", () => {
	it("shows the first line as the title and the rest after it", () => {
		expect(preview("# Why we hire slowly\n\n- one **bad** hire")).toEqual({
			title: "Why we hire slowly",
			rest: "one bad hire",
		});
		expect(preview("Pricing")).toEqual({ title: "Pricing", rest: "" });
		expect(preview("  \n---\n")).toEqual({ title: "---", rest: "" });
		expect(preview("")).toEqual({ title: "", rest: "" });
	});

	it("reads a blank line saved as &nbsp; as blank", () => {
		expect(preview("How are you?\n\nI hope you are well\n\n&nbsp;")).toEqual({
			title: "How are you?",
			rest: "I hope you are well",
		});
		expect(plain("a&nbsp;b")).toBe("a b");
	});

	it("takes markdown's marks off a line", () => {
		expect(plain("## Why we hire")).toBe("Why we hire");
		expect(plain("- one **bad** hire")).toBe("one bad hire");
		expect(plain("1. `ship` it")).toBe("ship it");
		expect(plain("> see [the post](https://example.com)")).toBe("see the post");
		expect(plain("- [x] done")).toBe("done");
	});
});

describe("regrouped", () => {
	/** The groups a b. */
	const ab = [group("a"), group("b")];

	it("adds a group on the right", () => {
		expect(ids(regrouped(ab, { kind: "added", group: group("c") }))).toEqual(["a", "b", "c"]);
	});

	it("leaves a group removed out", () => {
		expect(ids(regrouped(ab, { kind: "removed", id: "a" }))).toEqual(["b"]);
	});
});

describe("pending", () => {
	it("stands a group in under a pending id, holding no ideas", () => {
		expect(pendingGroup({ name: "Later", at: 7 })).toMatchObject({
			id: "pending:7",
			name: "Later",
			ideas: 0,
		});
	});

	it("stands an idea in under a pending id, untagged, in its group", () => {
		const groupId = IdeaGroupIdSchema.parse("g");
		const by = UserIdSchema.parse("u");

		expect(pendingIdea({ body: "Hire slowly", groupId, by, at: 7 })).toEqual({
			...idea("pending:7"),
			body: "Hire slowly",
			createdAt: 7,
			updatedAt: 7,
		});
	});
});

describe("toggled", () => {
	it("takes a tag off, or puts it on at the end", () => {
		expect(toggled(["a", "b"], "b")).toEqual(["a"]);
		expect(toggled(["a"], "b")).toEqual(["a", "b"]);
		expect(toggled([], "a")).toEqual(["a"]);
	});
});
