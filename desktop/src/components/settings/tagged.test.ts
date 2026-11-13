import { describe, expect, it } from "vitest";

import { type Change, changed, type Named, newTag, pending } from "@/components/settings/tagged";
import type { Loaded } from "@/hooks/command";

// A kept tag named `name`, its id its name in lower case: "Event" is `event`.
function tag(name: string): Named {
	return { id: name.toLowerCase(), name, description: `About ${name}.` };
}

function ready(...names: string[]): Loaded<Named[]> {
	return { state: "ready", data: names.map(tag) };
}

// The names a change leaves shown.
function names(shown: Loaded<Named[]>): string[] {
	if (shown.state !== "ready") throw new Error("the tags should stay loaded");
	return shown.data.map((each) => each.name);
}

const jobPost = newTag({ name: " Job post ", description: "Hiring. ", id: "1" });

describe("newTag", () => {
	it("trims what was typed and marks it pending", () => {
		expect(jobPost).toEqual({ id: "new-1", name: "Job post", description: "Hiring." });
		expect(pending(jobPost)).toBe(true);
		expect(pending(tag("Event"))).toBe(false);
	});
});

describe("changed", () => {
	it("adds a tag last", () => {
		expect(names(changed(ready("Event"), { kind: "add", tag: jobPost }))).toEqual([
			"Event",
			"Job post",
		]);
	});

	it("adds it once, when the fresh answer holds it already, whatever its case", () => {
		const shown = ready("Event", "job post");
		expect(changed(shown, { kind: "add", tag: jobPost })).toEqual(shown);
	});

	it("edits a tag in its place", () => {
		const made: Change = { kind: "update", id: "event", name: "Talk", description: "Talks." };
		const shown = changed(ready("Event", "Hiring"), made);
		expect(names(shown)).toEqual(["Talk", "Hiring"]);
		if (shown.state === "ready") expect(shown.data.at(0)?.description).toBe("Talks.");
	});

	it("removes a tag", () => {
		expect(names(changed(ready("Event", "Hiring"), { kind: "remove", id: "event" }))).toEqual([
			"Hiring",
		]);
	});

	it("leaves the tags alone while they load", () => {
		expect(changed({ state: "loading" }, { kind: "remove", id: "event" })).toEqual({
			state: "loading",
		});
	});
});
