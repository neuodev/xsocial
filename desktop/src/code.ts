import { safe } from "@xsocial/common";
import { useSyncExternalStore } from "react";
import { z } from "zod";

// The code's font size, picked in Settings › GitHub, as Zed's buffer font size: the size of a
// pull request's code in pixels, 12 by default (DESIGN.md's code block), any whole size from MIN
// to MAX, as Linear's font size menu offers them. Apart from the window's text size (size.ts):
// @xsocial/ui's `text-code` token reads `--code-size`, its line height following in step.
export const DEFAULT = 12;
export const MIN = 10;
export const MAX = 24;
const SizeSchema = z.int().min(MIN).max(MAX);

// Every size offered, in order: 10, 11, … 24.
export const SIZES: readonly number[] = Array.from({ length: MAX - MIN + 1 }, (_, at) => MIN + at);

// A preference of this window alone, kept in the webview's storage as the theme is, and read
// before the first paint so the code never jumps.
const KEY = "code-size";

const listeners = new Set<() => void>();
let current: number = stored();

// The saved size, or the default when there is none, storage cannot be read, or it holds
// anything but a whole size in range.
//
// | stored   | size |
// | -------- | ---- |
// | nothing  | 12   |
// | `"14"`   | 14   |
// | `"40"`   | 12   |
// | `"big"`  | 12   |
function stored(): number {
	const read = safe(() => localStorage.getItem(KEY));
	if (read.errored()) return DEFAULT;
	const parsed = SizeSchema.safeParse(Number(read.unwrap()));
	if (!parsed.success) return DEFAULT;
	return parsed.data;
}

function apply() {
	document.documentElement.style.setProperty("--code-size", `${current}px`);
}

// Applies the saved size. Called once, before the app renders.
export function startCodeSize() {
	apply();
}

// Switches to a size and remembers it for the next launch; one out of range changes nothing.
export function setCodeSize(size: number) {
	const parsed = SizeSchema.safeParse(size);
	if (!parsed.success) return;
	safe(() => localStorage.setItem(KEY, String(parsed.data)));
	current = parsed.data;
	apply();
	for (const listener of listeners) listener();
}

// The picked size, re-rendering whenever it changes.
export function useCodeSize(): number {
	return useSyncExternalStore(subscribe, () => current);
}

function subscribe(listener: () => void) {
	listeners.add(listener);
	return () => listeners.delete(listener);
}
