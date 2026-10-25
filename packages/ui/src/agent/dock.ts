// How wide the agent may be, docked at the window's right (panel.tsx, `Docked`), Zed-style: the
// width the user dragged it to, kept to what leaves the screen beside it room to work. Pure, so
// it is tested without a window: the window's width is passed in.

// The narrowest the docked agent gets, about the floating one's 26rem: its messages and box
// still read.
export const MIN_WIDTH = 320;

// The widest: 800px, and never past 60% of the window, so the screen keeps the rest.
export const MAX_WIDTH = 800;
const MAX_SHARE = 0.6;

// The width it opens at the first time, the floating column's 26rem.
export const FIRST_WIDTH = 416;

// How far one press of ← or → moves its edge, on the handle.
export const STEP = 16;

// `width` kept within the bounds a window `window` pixels wide leaves, rounded to whole pixels.
// The narrowest wins over the widest in a window too small for both.
//
// | width | window | within |
// | ----- | ------ | ------ |
// | 500   | 1440   | 500    |
// | 200   | 1440   | 320    |
// | 1000  | 1440   | 800    |
// | 700   | 1000   | 600    |  60% of 1000
// | 400   | 400    | 320    |  60% is 240, under the narrowest
export function widthWithin(width: number, window: number): number {
	const widest = Math.max(MIN_WIDTH, Math.min(MAX_WIDTH, Math.floor(window * MAX_SHARE)));
	return Math.round(Math.min(widest, Math.max(MIN_WIDTH, width)));
}

// The width after dragging the agent's left edge from `from` to `to` (pointer x, in pixels), its
// width `was` when the drag began: leftwards widens it, as the edge moves away from the window's
// right. `widthWithin` then keeps it in bounds.
//
//   was 416, from 1000 to 900 → 516; from 1000 to 1100 → 316
export function dragged({ was, from, to }: { was: number; from: number; to: number }): number {
	return was + (from - to);
}

// The width after a key on the handle: ← widens by STEP (the edge moves left), → narrows; any
// other key, none (null), so the key is left to the browser.
//
//   416, "ArrowLeft" → 432; 416, "ArrowRight" → 400; 416, "Enter" → null
export function keyed(width: number, key: string): number | null {
	if (key === "ArrowLeft") return width + STEP;
	if (key === "ArrowRight") return width - STEP;
	return null;
}
