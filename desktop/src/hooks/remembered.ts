import { safe } from "@xsocial/common";
import { useState } from "react";
import type { z } from "zod";

// Where the user was in the window, kept across launches, so reopening the app shows what was
// open when it closed: the screen picked in the sidebar, each screen's tab (Content's Refs,
// Settings' AI), the lead whose page was open. A `useState` that remembers.
//
//   const [tab, setTab] = useRemembered("screen", TabSchema, "activity");
//
// Like the theme (theme.ts), it is the window's own and nothing the app or Claude reads, so it
// stays in the webview's storage, read synchronously as the screen first renders, so it never
// flashes the default first. What was kept is read back through `schema`: what no longer fits
// (a tab since removed) opens on `initial` instead, as does a first launch.
export function useRemembered<T>(
	key: string,
	schema: z.ZodType<T>,
	initial: T,
): [T, (value: T) => void] {
	const stored = `remembered:${key}`;
	const [value, setValue] = useState<T>(() => recalled(stored, schema, initial));

	function remember(next: T) {
		setValue(next);
		safe(() => localStorage.setItem(stored, JSON.stringify(next)));
	}

	return [value, remember];
}

// What was kept under `key`, read through `schema`; `initial` when nothing was, it can't be
// read, or it no longer fits.
//
// | kept                     | schema            | value     |
// | ------------------------ | ----------------- | --------- |
// | nothing                  | any               | `initial` |
// | `"refs"`                 | ideas/refs/…      | `"refs"`  |
// | `"drafts"` (gone since)  | ideas/refs/…      | `initial` |
// | `not json`               | any               | `initial` |
export function recalled<T>(key: string, schema: z.ZodType<T>, initial: T): T {
	const read = safe(() => localStorage.getItem(key));
	if (read.errored()) return initial;
	const text = read.unwrap();
	if (text === null) return initial;
	const parsed = safe(() => JSON.parse(text));
	if (parsed.errored()) return initial;
	const fits = schema.safeParse(parsed.unwrap());
	if (!fits.success) return initial;
	return fits.data;
}
