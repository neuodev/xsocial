import type { ActivityCard, Importance } from "@xsocial/common";
import type { ImportanceCounts } from "@xsocial/ui";

// The rules behind To review's importance sub-tabs, kept apart from React so they are tested on
// their own (levels.test.ts). The panel holds every activity to review (load.ts), so it narrows
// and counts them itself, as the app does for the desktop window
// (src-tauri/src/models/activities.rs, `IMPORTANCE`).

// The level an activity is filed under: the one Claude judged, or medium for one not ranked yet
// (its suggestion still being written), as what fits neither high nor low.
//
//   importance "high" → "high"; importance null → "medium"
export function levelOf(card: ActivityCard): Importance {
	const { importance } = card.activity;
	if (importance === null) return "medium";
	return importance;
}

// The cards of one level, in their order; every card for null (All).
//
//   [high a, unranked b, low c], "medium" → [b]; null → [a, b, c]
export function atLevel(cards: ActivityCard[], importance: Importance | null): ActivityCard[] {
	if (importance === null) return cards;
	return cards.filter((card) => levelOf(card) === importance);
}

// How many cards are at each level.
//
//   [high, high, unranked, low] → { high: 2, medium: 1, low: 1 }
export function countLevels(cards: ActivityCard[]): ImportanceCounts {
	const count = (importance: Importance) => atLevel(cards, importance).length;
	return { high: count("high"), medium: count("medium"), low: count("low") };
}
