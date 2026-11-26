import type { StagePreview } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import {
	DEFAULT_STAGE_RULE,
	draftRule,
	isSameRule,
	listStageMoves,
	parseDraft,
	parseSetting,
	writeSettingValue,
} from "@/components/settings/rule";

describe("a stage setting's field", () => {
	it("reads a whole number within its bounds", () => {
		expect(parseSetting("warmWindowDays", "45")).toBe(45);
		expect(parseSetting("warmWindowDays", " 365 ")).toBe(365);
		expect(parseSetting("warmSignals", "20")).toBe(20);
	});

	it("refuses one out of bounds, empty, or not whole", () => {
		expect(parseSetting("warmWindowDays", "0")).toBeNull();
		expect(parseSetting("warmWindowDays", "366")).toBeNull();
		expect(parseSetting("warmSignals", "21")).toBeNull();
		expect(parseSetting("warmSignals", "")).toBeNull();
		expect(parseSetting("warmSignals", "2.5")).toBeNull();
		expect(parseSetting("warmSignals", "two")).toBeNull();
	});

	it("writes days with their unit, counts bare", () => {
		expect(writeSettingValue("coldSilenceDays", 45)).toBe("45 days");
		expect(writeSettingValue("coldComments", 5)).toBe("5");
	});
});

describe("the stage settings' draft", () => {
	it("reads back the rule it was written from", () => {
		const draft = draftRule(DEFAULT_STAGE_RULE);

		expect(draft.warmWindowDays).toBe("30");
		expect(draft.inviteDays).toBe("30");
		expect(parseDraft(draft)).toEqual(DEFAULT_STAGE_RULE);
	});

	it("reads a changed field into its place in the rule", () => {
		const draft = { ...draftRule(DEFAULT_STAGE_RULE), coldSilenceDays: "60" };
		const draftedRule = parseDraft(draft);

		expect(draftedRule?.cold.silenceDays).toBe(60);
		expect(draftedRule !== null && isSameRule(draftedRule, DEFAULT_STAGE_RULE)).toBe(false);
	});

	it("is no rule while any field is out of bounds", () => {
		expect(parseDraft({ ...draftRule(DEFAULT_STAGE_RULE), warmComments: "" })).toBeNull();
		expect(parseDraft({ ...draftRule(DEFAULT_STAGE_RULE), inviteDays: "400" })).toBeNull();
	});
});

describe("the preview's moves", () => {
	it("keeps only the stages whose count would change, in order", () => {
		const preview: StagePreview = {
			counts: [
				{ stage: "new", saved: 1200, proposed: 1200 },
				{ stage: "warming", saved: 255, proposed: 239 },
				{ stage: "warm", saved: 25, proposed: 41 },
				{ stage: "cold", saved: 12, proposed: 12 },
			],
		};

		expect(listStageMoves(preview)).toEqual([
			{ stage: "warming", saved: 255, proposed: 239 },
			{ stage: "warm", saved: 25, proposed: 41 },
		]);
	});
});
