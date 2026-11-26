import { LeadIdSchema, UserIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Lead } from "@/api";
import {
	addChange,
	applyChanges,
	findPicked,
	predictMarkedStage,
	toggleAll,
	toggleLead,
	UNCHANGED,
} from "@/components/leads/filter";

/** A lead's id from a fixture's text: "a" → the LeadId "a". */
const leadId = (text: string) => LeadIdSchema.parse(text);

/** A member's id from a fixture's text: "jane" → the UserId "jane". */
const userId = (text: string) => UserIdSchema.parse(text);

/** The leads picked, by their ids' texts: makePicked("a", "b") → a Set of the LeadIds a and b. */
const makePicked = (...ids: string[]) => new Set(ids.map(leadId));

const makeLead = (id: string, name: string | null, slug: string): Lead => ({
	id: leadId(id),
	ownerId: userId("omar"),
	linkedinUrl: `https://www.linkedin.com/in/${slug}`,
	name,
	pictureUrl: null,
	headline: null,
	location: null,
	createdAt: 1791000000000,
	removedAt: null,
	archivedAt: null,
	tagIds: [],
	companyTagIds: [],
	stage: null,
});

const jane = makeLead("a", "Jane Doe", "jane-doe-42");
const sam = makeLead("b", null, "sam-smith");
const kim = makeLead("c", "Kim Lee", "kim-lee");

describe("toggleLead", () => {
	it("picks a lead that was not picked, and drops one that was", () => {
		expect(toggleLead(makePicked("a"), leadId("b"))).toEqual(new Set(["a", "b"]));
		expect(toggleLead(makePicked("a"), leadId("a"))).toEqual(new Set());
	});
});

describe("findPicked", () => {
	it("counts only the picked leads the search shows", () => {
		expect(findPicked([jane, sam], makePicked("b", "c"))).toEqual([sam]);
	});
});

describe("toggleAll", () => {
	it("picks every lead shown when some are not picked", () => {
		expect(toggleAll([jane, sam], makePicked())).toEqual(new Set(["a", "b"]));
		expect(toggleAll([jane, sam], makePicked("a"))).toEqual(new Set(["a", "b"]));
	});

	it("drops the leads shown when all are picked, keeping those the search hides", () => {
		expect(toggleAll([jane, sam], makePicked("a", "b", "c"))).toEqual(new Set(["c"]));
	});

	it("leaves the selection be when nothing is shown", () => {
		expect(toggleAll([], new Set([kim.id]))).toEqual(new Set(["c"]));
	});
});

describe("applyChanges", () => {
	it("leaves out the leads gone and shows those given as their new owner's", () => {
		const moved = addChange(addChange(UNCHANGED, { kind: "gone", ids: [leadId("b")] }), {
			kind: "given",
			ids: [leadId("c")],
			owner: userId("jane"),
		});

		expect(applyChanges([jane, sam, kim], moved)).toEqual([jane, { ...kim, ownerId: "jane" }]);
	});

	it("keeps the later owner of a lead given twice", () => {
		const givenOnce = addChange(UNCHANGED, {
			kind: "given",
			ids: [leadId("a")],
			owner: userId("jane"),
		});
		const givenTwice = addChange(givenOnce, {
			kind: "given",
			ids: [leadId("a")],
			owner: userId("lina"),
		});

		expect(applyChanges([jane], givenTwice)).toEqual([{ ...jane, ownerId: "lina" }]);
	});

	it("shows the leads marked in the stage the mark moves them to", () => {
		const connectedJane: Lead = { ...jane, stage: "connected" };
		const warmKim: Lead = { ...kim, stage: "warm" };
		const marked = addChange(UNCHANGED, {
			kind: "marked",
			ids: [leadId("a"), leadId("c")],
			mark: "messaged",
		});

		expect(applyChanges([connectedJane, warmKim], marked)).toEqual([
			{ ...connectedJane, stage: "messaged" },
			warmKim,
		]);
	});

	it("shows the leads loaded as they are with no move made", () => {
		expect(applyChanges([jane, sam], UNCHANGED)).toEqual([jane, sam]);
	});
});

describe("predictMarkedStage", () => {
	it("moves a lead as the API's rule does: converted always, messaged once connected", () => {
		expect(predictMarkedStage("connected", "messaged")).toBe("messaged");
		expect(predictMarkedStage("warm", "messaged")).toBe("warm");
		expect(predictMarkedStage("warm", "converted")).toBe("converted");
		expect(predictMarkedStage("abandoned", "converted")).toBe("abandoned");
		expect(predictMarkedStage(null, "messaged")).toBeNull();
	});
});
