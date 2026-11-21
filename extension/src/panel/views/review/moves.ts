import type { Importance, ToReview } from "@xsocial/common";

import type { Acts, Shelf } from "@/panel/views/review/load";

// Where in To review an activity is: waiting in it (null), or on a shelf.
type Place = Shelf | null;

// Where each act (load.ts, `Acts`) takes its activity: back to waiting (null), onto a shelf, or out of To review
// altogether ("gone": settled, or deleted).
//
// | act       | to        |
// | --------- | --------- |
// | settle    | gone      |
// | snooze    | snoozed   |
// | wake      | waiting   |
// | archive   | archived  |
// | unarchive | waiting   |
// | remove    | gone      |
export const DESTINATIONS: Record<keyof Acts, Place | "gone"> = {
	settle: "gone",
	snooze: "snoozed",
	wake: null,
	archive: "archived",
	unarchive: null,
	remove: "gone",
};

// The tabs' counts once an activity of `importance` (null: unranked, counted with medium) moved
// `from` where it was `to` where its act takes it: what the panel shows at once, before the app
// answers, which it then reads again.
//
// | counts (total, high, snoozed, archived) | move                        | counts after   |
// | --------------------------------------- | --------------------------- | -------------- |
// | 12, 3, 0, 4                             | high, waiting → gone        | 11, 2, 0, 4    |
// | 12, 3, 0, 4                             | high, waiting → snoozed     | 11, 2, 1, 4    |
// | 12, 3, 1, 4                             | high, snoozed → waiting     | 13, 4, 0, 4    |
// | 12, 3, 0, 4                             | low, archived → gone        | 12, 3, 0, 3    |
// | 0, 0, 0, 0 (already counted elsewhere)  | high, waiting → gone        | 0, 0, 0, 0     |
export function moved(
	counts: ToReview,
	move: { importance: Importance | null; from: Place; to: Place | "gone" },
): ToReview {
	const level = levelOf(move.importance);
	const taken = shifted(counts, { place: move.from, level, by: -1 });
	if (move.to === "gone") return taken;
	return shifted(taken, { place: move.to, level, by: 1 });
}

// `counts` with one activity of `level` more (`by` 1) or fewer (-1) at `place`, never below 0.
function shifted(
	counts: ToReview,
	{ place, level, by }: { place: Place; level: Importance; by: 1 | -1 },
): ToReview {
	if (place === "snoozed") return { ...counts, snoozed: atLeastNone(counts.snoozed + by) };
	if (place === "archived") return { ...counts, archived: atLeastNone(counts.archived + by) };
	return {
		...counts,
		total: atLeastNone(counts.total + by),
		byImportance: {
			...counts.byImportance,
			[level]: atLeastNone(counts.byImportance[level] + by),
		},
	};
}

// The level an activity is counted at: its importance, an unranked one with medium, as the app
// counts it (src-tauri/src/models/activities.rs, `ImportanceCounts`).
function levelOf(importance: Importance | null): Importance {
	if (importance === null) return "medium";
	return importance;
}

function atLeastNone(count: number): number {
	return Math.max(0, count);
}
