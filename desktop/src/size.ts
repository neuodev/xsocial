import { safe } from "@xsocial/common";
import { useSyncExternalStore } from "react";
import { z } from "zod";

// The window's text size, picked in Settings: the size of body text in pixels, 14 by default
// (DESIGN.md's), one of the presets or any whole size from MIN to MAX. The rest of the type
// scale follows in step: @xsocial/ui's text tokens are multiplied by `--text-scale`, which is
// the pick over 14 (`scale`).
export const PRESETS = [14, 16, 18] as const;
export const DEFAULT = 14;
export const MIN = 12;
export const MAX = 24;
const SizeSchema = z.int().min(MIN).max(MAX);

// A preference of this window alone, kept in the webview's storage as the theme is, and read
// before the first paint so the text never jumps.
const KEY = "text-size";

const listeners = new Set<() => void>();
let current: number = stored();

// The saved size, or the default when there is none, storage cannot be read, or it holds
// anything but a whole size in range.
//
// | stored   | size |
// | -------- | ---- |
// | nothing  | 14   |
// | `"18"`   | 18   |
// | `"15"`   | 15   |
// | `"40"`   | 14   |
// | `"big"`  | 14   |
function stored(): number {
	const read = safe(() => localStorage.getItem(KEY));
	if (read.errored()) return DEFAULT;
	const parsed = SizeSchema.safeParse(Number(read.unwrap()));
	if (!parsed.success) return DEFAULT;
	return parsed.data;
}

// What the text tokens are multiplied by: 14 → 1, 16 → 16/14 ≈ 1.143, 18 → 18/14 ≈ 1.286.
export function scale(size: number): number {
	return size / DEFAULT;
}

function apply() {
	document.documentElement.style.setProperty("--text-scale", String(scale(current)));
}

// Applies the saved size. Called once, before the app renders.
export function startSize() {
	apply();
}

// Switches to a size and remembers it for the next launch. False, changing nothing, for a size
// that is not whole or out of range (a custom size being typed, e.g. "1" on the way to "15").
export function setSize(size: number): boolean {
	const parsed = SizeSchema.safeParse(size);
	if (!parsed.success) return false;
	safe(() => localStorage.setItem(KEY, String(parsed.data)));
	current = parsed.data;
	apply();
	for (const listener of listeners) listener();
	return true;
}

// The picked size, re-rendering whenever it changes.
export function useSize(): number {
	return useSyncExternalStore(subscribe, () => current);
}

function subscribe(listener: () => void) {
	listeners.add(listener);
	return () => listeners.delete(listener);
}
