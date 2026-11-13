import { useState } from "react";

/**
 * A value shown optimistically where no reload can be awaited (a menu shared by many screens,
 * each loading its own data): `hold(next)` shows `next` at once, over `value`, until `value`
 * itself changes, as the screen loads again with the truth; `drop()` shows `value` again, for a
 * refusal. Where the screen's reload can be awaited, use `useOptimistic` (or `useSaved`) instead.
 *
 *   const [chosen, hold, drop] = useHeld(tagIds);
 *   hold([...chosen, id]);                 // checked at once
 *   const saved = await toastFailure(save());
 *   if (!saved) drop();                    // unchecked again on a refusal
 *
 * | value  | hold     | shows | value then | shows  |
 * | ------ | -------- | ----- | ---------- | ------ |
 * | [a]    | [a b]    | [a b] | [a] still  | [a b]  |
 * | [a]    | [a b]    | [a b] | [a b]      | [a b]  |
 * | [a]    | [a b]    | [a b] | [a c]      | [a c]  |
 *
 * Values are compared by their JSON, so a list made afresh each render still counts as the same.
 */
export function useHeld<T>(value: T): [T, (next: T) => void, () => void] {
	const [held, setHeld] = useState<Held<T> | null>(null);
	const now = JSON.stringify(value);

	/** What is held shows only while what it was held over is still the value. */
	const shown = held !== null && held.over === now ? held.next : value;

	return [shown, (next) => setHeld({ over: now, next }), () => setHeld(null)];
}

/** A value held over another, shown until that other one changes. */
type Held<T> = {
	/** The value it was held over, as JSON: `["a"]`. */
	over: string;
	/** The value shown meanwhile: `["a","b"]` as a list. */
	next: T;
};
