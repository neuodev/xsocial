import { z } from "zod";

/**
 * How wide the Xsocial panel beside the in-app browser may be, in pixels: the width the user
 * dragged its edge to, kept to what leaves its cards readable and the browser room to work. Pure,
 * so it is tested without a window.
 */

/** The narrowest, the extension's side panel's own narrowest: a card's text still reads. */
export const MIN_WIDTH = 320;

/** The widest: past it the cards' lines grow too long to read, and the site too narrow. */
export const MAX_WIDTH = 640;

/** The width it opens at the first time, close to Chrome's side panel. */
export const FIRST_WIDTH = 360;

/** How far one press of ← or → moves its edge, on the handle. */
const STEP = 16;

/** A width as remembered: whole pixels, read back through it (hooks/remembered.ts). */
export const WidthSchema = z.int().positive();

/**
 * `width` kept within MIN_WIDTH and MAX_WIDTH, in whole pixels.
 *
 * | width | within |
 * | ----- | ------ |
 * | 400   | 400    |
 * | 200   | 320    |
 * | 900   | 640    |
 * | 400.6 | 401    |
 */
export function widthWithin(width: number): number {
	return Math.round(Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, width)));
}

/**
 * The width after dragging the panel's left edge from `from` to `to` (pointer x, in pixels), its
 * width `was` when the drag began: leftwards widens it, the edge moving away from the screen's
 * right; `widthWithin` then keeps it in bounds.
 *
 *   was 360, from 1000 to 900 → 460; from 1000 to 1100 → 260 → 320
 */
export function dragged({ was, from, to }: { was: number; from: number; to: number }): number {
	return widthWithin(was + (from - to));
}

/**
 * The width after a key on the handle: ← widens by STEP (the edge moves left), → narrows; any
 * other key, none (null), so the key is left to the webview.
 *
 *   360, "ArrowLeft" → 376;  360, "ArrowRight" → 344;  360, "Enter" → null
 */
export function keyed(width: number, key: string): number | null {
	if (key === "ArrowLeft") return widthWithin(width + STEP);
	if (key === "ArrowRight") return widthWithin(width - STEP);
	return null;
}
