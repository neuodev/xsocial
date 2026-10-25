import { describe, expect, it } from "vitest";

import { grouped, pageOfThing, type Thing, typedOf } from "@/components/spotlight/things";

const thing = (kind: Thing["kind"], id: string): Thing => ({ kind, id, title: id, detail: null });

describe("typedOf", () => {
	it("reads a kind searched alone by its name and a colon, whatever their case", () => {
		expect(typedOf("leads: jane")).toMatchObject({ scope: { kind: "lead" }, words: "jane" });
		expect(typedOf("Leads:jane")).toMatchObject({ scope: { kind: "lead" }, words: "jane" });
		expect(typedOf("posts:")).toMatchObject({ scope: { kind: "publication" }, words: "" });
	});

	it("searches everything without a kind's name and a colon", () => {
		expect(typedOf("leads jane")).toEqual({ scope: null, words: "leads jane" });
		expect(typedOf("notes: jane")).toEqual({ scope: null, words: "notes: jane" });
		expect(typedOf("  hiring ")).toEqual({ scope: null, words: "hiring" });
	});
});

describe("grouped", () => {
	it("groups things by kind in the groups' order, leaving out kinds with none", () => {
		const groups = grouped([thing("idea", "i1"), thing("lead", "l1"), thing("lead", "l2")]);
		expect(groups.map((group) => group.scope.group)).toEqual(["Leads", "Ideas"]);
		expect(groups.at(0)?.things.map((each) => each.id)).toEqual(["l1", "l2"]);
	});
});

describe("pageOfThing", () => {
	it("opens each kind on the page that holds it", () => {
		expect(pageOfThing(thing("channel", "c1"))).toEqual({ tab: "content", page: "channels" });
		expect(pageOfThing(thing("member", "u1"))).toEqual({ tab: "settings", page: "org" });
		expect(pageOfThing(thing("strategy", "voice.tone"))).toEqual({
			tab: "content",
			page: "strategy",
		});
	});

	it("opens a setting where it lives", () => {
		expect(pageOfThing(thing("setting", "engine"))).toEqual({ tab: "settings", page: "ai" });
		expect(pageOfThing(thing("setting", "instructions"))).toEqual({
			tab: "content",
			page: "strategy",
		});
		expect(pageOfThing(thing("setting", "time-zone"))).toEqual({
			tab: "settings",
			page: "publishing",
		});
	});
});
