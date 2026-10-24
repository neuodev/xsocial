import type { MemberStrategy, Pillar, Strategy, Style, Voice } from "@xsocial/common";

// What the Strategy page's form edits with (docs/strategy.md, §10): the empty shapes a part
// starts from, and how a list, a text or a number changes as it is typed, each pure.

export const EMPTY_VOICE: Voice = {
	traits: [],
	tone: { serious: null, formal: null, respectful: null, matterOfFact: null },
	situations: [],
};

export const EMPTY_STYLE: Style = {
	languages: [],
	prefer: [],
	avoid: [],
	emoji: null,
	hashtags: null,
	ownHashtags: [],
	links: null,
	mentions: null,
	length: { comment: null, post: null },
	spelling: null,
	formatting: null,
};

// A new pillar, named as it is added, its id its own.
export function newPillar(): Pillar {
	return {
		id: newId(),
		name: "",
		about: null,
		audienceIds: [],
		goal: null,
		share: null,
		topics: [],
		formats: [],
	};
}

export const EMPTY_STRATEGY: Strategy = {
	positioning: { oneLiner: null, category: null, alternatives: [], differentiators: [] },
	audiences: [],
	messaging: { valueProposition: null, messages: [] },
	pillars: [],
	voice: EMPTY_VOICE,
	style: EMPTY_STYLE,
	examples: [],
	goals: [],
	channels: [],
	designSystem: [],
};

export const EMPTY_MEMBER_STRATEGY: MemberStrategy = {
	role: null,
	expertise: [],
	facts: [],
	goals: [],
	orgPillars: [],
	pillars: [],
	voice: EMPTY_VOICE,
	style: EMPTY_STYLE,
	examples: [],
	instructions: null,
};

// A short id of its own for what the strategy names by id (a pillar, an audience): "3f9c2a1b".
export function newId(): string {
	return crypto.randomUUID().slice(0, 8);
}

// `list` with the item at `at` replaced by `item`.
//
// | list      | at | item | replaced  |
// | --------- | -- | ---- | --------- |
// | [a, b, c] | 1  | x    | [a, x, c] |
// | [a]       | 3  | x    | [a]       |
export function replaced<T>(list: readonly T[], at: number, item: T): T[] {
	return list.map((each, index) => (index === at ? item : each));
}

// `list` without the item at `at`: [a, b, c] at 1 → [a, c].
export function removed<T>(list: readonly T[], at: number): T[] {
	return list.filter((_, index) => index !== at);
}

// A text field's value for a text that may be unset: "" for none.
export function textOf(value: string | null): string {
	if (value === null) return "";
	return value;
}

// A typed text as kept: none when blank, else as typed. "  " → null; "Lead" → "Lead".
export function typed(text: string): string | null {
	if (text.trim() === "") return null;
	return text;
}

// A typed number as kept: none when blank or not a whole number. "40" → 40; "" → null;
// "4.5" → null; "abc" → null.
export function wholeOf(text: string): number | null {
	if (text.trim() === "") return null;
	const value = Number(text);
	if (!Number.isInteger(value)) return null;
	return value;
}

// A number field's value for a number that may be unset: "" for none.
export function numberText(value: number | null): string {
	if (value === null) return "";
	return String(value);
}

// Whether what is edited differs from what is saved, by value.
export function changed<T>(saved: T, edited: T): boolean {
	return JSON.stringify(saved) !== JSON.stringify(edited);
}

// `values` with `value` taken off when it was in, put on at the end when not.
//
// | values      | value | toggled     |
// | ----------- | ----- | ----------- |
// | [text, pdf] | pdf   | [text]      |
// | [text]      | image | [text, image] |
export function toggled<T>(values: readonly T[], value: T): T[] {
	if (values.includes(value)) return values.filter((each) => each !== value);
	return [...values, value];
}

// A word added to a list of words: trimmed, and once whatever its case; the list as it was for a
// blank one or one already in it. ["game-changer"] + " Delve " → ["game-changer", "Delve"].
export function withWord(words: readonly string[], word: string): string[] {
	const trimmed = word.trim();
	if (trimmed === "") return [...words];
	const lower = trimmed.toLowerCase();
	if (words.some((each) => each.toLowerCase() === lower)) return [...words];
	return [...words, trimmed];
}
