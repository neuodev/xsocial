import { type StagePreview, type StageRule, StageRuleSchema } from "@xsocial/common";
import { filter, isDeepEqual, mapToObj } from "remeda";

// The org's stage settings as Settings → Org → Stages edits them (docs/warm.md, §3): the six
// numbers a lead's stage is decided by, each typed into its own field, checked against the same
// bounds as core's `check_stage_rule` (packages/core/src/stages/rule.rs), and, before saving,
// what the change would do to each stage's count.

/** The fewest days a day setting takes, as core's `MIN_DAYS`. */
export const MIN_DAYS = 1;

/** The most days a day setting takes, a year, as core's `MAX_DAYS`. */
export const MAX_DAYS = 365;

/** The fewest signals or comments a count setting takes, as core's `MIN_COUNT`. */
export const MIN_COUNT = 1;

/** The most signals or comments a count setting takes, as core's `MAX_COUNT`. */
export const MAX_COUNT = 20;

/** The settings each org starts with, as core's `StageRule::DEFAULT`. */
export const DEFAULT_STAGE_RULE: StageRule = {
	warm: { windowDays: 30, signals: 2, comments: 3 },
	cold: { comments: 5, silenceDays: 45 },
	inviteDays: 30,
};

/** The six settings, in the order the page lists them: what makes a lead warm, then cold. */
export const RULE_SETTINGS = [
	"warmWindowDays",
	"warmSignals",
	"warmComments",
	"coldComments",
	"coldSilenceDays",
	"inviteDays",
] as const;

/** One of the six settings. */
export type RuleSetting = (typeof RULE_SETTINGS)[number];

/** What a setting counts: days, or signals and comments. */
type SettingUnit = "days" | "count";

/** Each setting's unit, which gives its bounds and how its value is written. */
const UNIT_BY_SETTING: Record<RuleSetting, SettingUnit> = {
	warmWindowDays: "days",
	warmSignals: "count",
	warmComments: "count",
	coldComments: "count",
	coldSilenceDays: "days",
	inviteDays: "days",
};

/** Where each setting sits in the nested rule, read from it. */
const READER_BY_SETTING: Record<RuleSetting, (stageRule: StageRule) => number> = {
	warmWindowDays: (stageRule) => stageRule.warm.windowDays,
	warmSignals: (stageRule) => stageRule.warm.signals,
	warmComments: (stageRule) => stageRule.warm.comments,
	coldComments: (stageRule) => stageRule.cold.comments,
	coldSilenceDays: (stageRule) => stageRule.cold.silenceDays,
	inviteDays: (stageRule) => stageRule.inviteDays,
};

/** The six settings as typed, each its field's text, so clearing one to retype keeps it empty. */
export type RuleDraft = Record<RuleSetting, string>;

/** One stage whose count a change would move: how many leads it holds now, and would after. */
export type StageMove = StagePreview["counts"][number];

/** Reads one setting's number from the rule: `warmWindowDays` of the default → 30. */
export function readSetting(stageRule: StageRule, setting: RuleSetting): number {
	return READER_BY_SETTING[setting](stageRule);
}

/** Writes a setting's value as the page says it: 30 days → "30 days"; 2 signals → "2". */
export function writeSettingValue(setting: RuleSetting, value: number): string {
	if (UNIT_BY_SETTING[setting] === "days") return `${value} days`;
	return String(value);
}

/** Whether a setting counts days, for its field's "days" after it. */
export function isDaySetting(setting: RuleSetting): boolean {
	return UNIT_BY_SETTING[setting] === "days";
}

/** The bounds a setting's number must fall within: 1 to 365 for days, 1 to 20 for counts. */
export function findSettingBounds(setting: RuleSetting): { min: number; max: number } {
	if (UNIT_BY_SETTING[setting] === "days") return { min: MIN_DAYS, max: MAX_DAYS };
	return { min: MIN_COUNT, max: MAX_COUNT };
}

/** Writes the rule's six numbers as the fields' texts: the default → `{ warmWindowDays: "30", … }`. */
export function draftRule(stageRule: StageRule): RuleDraft {
	return mapToObj(RULE_SETTINGS, (setting) => [setting, String(readSetting(stageRule, setting))]);
}

/**
 * Reads one field's text as its setting's number, or null when it is not a whole number within
 * the setting's bounds:
 *
 * | setting        | typed | number |
 * | -------------- | ----- | ------ |
 * | warmWindowDays | "45"  | 45     |
 * | warmWindowDays | "0"   | null   |
 * | warmSignals    | "21"  | null   |
 * | warmSignals    | ""    | null   |
 * | warmSignals    | "2.5" | null   |
 */
export function parseSetting(setting: RuleSetting, typed: string): number | null {
	// An empty field reads as 0, which every setting's bounds refuse.
	const typedNumber = Number(typed.trim());
	if (!Number.isInteger(typedNumber)) return null;
	const bounds = findSettingBounds(setting);
	if (typedNumber < bounds.min || typedNumber > bounds.max) return null;
	return typedNumber;
}

/** Reads the six fields as a rule, or null while any is not a number within its bounds. */
export function parseDraft(draft: RuleDraft): StageRule | null {
	const parsedRule = StageRuleSchema.safeParse({
		warm: {
			windowDays: parseSetting("warmWindowDays", draft.warmWindowDays),
			signals: parseSetting("warmSignals", draft.warmSignals),
			comments: parseSetting("warmComments", draft.warmComments),
		},
		cold: {
			comments: parseSetting("coldComments", draft.coldComments),
			silenceDays: parseSetting("coldSilenceDays", draft.coldSilenceDays),
		},
		inviteDays: parseSetting("inviteDays", draft.inviteDays),
	});
	if (!parsedRule.success) return null;
	return parsedRule.data;
}

/** Whether two rules hold the same six numbers. */
export function isSameRule(firstRule: StageRule, secondRule: StageRule): boolean {
	return isDeepEqual(firstRule, secondRule);
}

/**
 * The stages a change would move, in the cycle's order as the API lists them, those it leaves
 * alone left out: `[{ warm, saved 25, proposed 41 }, { warming, 255, 255 }]` → the warm one.
 */
export function listStageMoves(preview: StagePreview): StageMove[] {
	return filter(preview.counts, (stageCount) => stageCount.saved !== stageCount.proposed);
}
