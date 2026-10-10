import { getCurrentWindow } from "@tauri-apps/api/window";
import { safe, safeAsync } from "@xsocial/common";
import { useSyncExternalStore } from "react";
import { z } from "zod";

// The window's theme, picked in Settings: `system` follows the computer's light or dark mode,
// and changes with it; `light` and `dark` hold whatever the computer does.
export const THEMES = ["system", "light", "dark"] as const;
const ThemeSchema = z.enum(THEMES);
export type Theme = z.infer<typeof ThemeSchema>;

// The pick is a preference of this window alone, with no bearing on the leads, the runs or
// Claude, so it stays in the webview's storage rather than the database: read synchronously
// before the first paint, it never flashes the wrong theme.
const KEY = "theme";

// Whether the computer is in dark mode. While a theme is forced, the native window follows it
// (below), and this query reports the forced theme instead; it only matters for `system`.
const DARK = window.matchMedia("(prefers-color-scheme: dark)");

const listeners = new Set<() => void>();
let current: Theme = stored();

// The saved pick, or `system` when there is none yet or storage cannot be read.
//
// | stored         | theme    |
// | -------------- | -------- |
// | nothing        | `system` |
// | `"dark"`       | `dark`   |
// | `"sepia"`      | `system` |
function stored(): Theme {
	const read = safe(() => localStorage.getItem(KEY));
	if (read.errored()) return "system";
	const parsed = ThemeSchema.safeParse(read.unwrap());
	if (!parsed.success) return "system";
	return parsed.data;
}

// The theme the window shows: the pick, or for `system`, the computer's.
//
// | pick     | computer | shows   |
// | -------- | -------- | ------- |
// | `system` | dark     | `dark`  |
// | `system` | light    | `light` |
// | `light`  | dark     | `light` |
function shown(theme: Theme): "light" | "dark" {
	if (theme !== "system") return theme;
	if (DARK.matches) return "dark";
	return "light";
}

// Paints the theme: `data-theme` on <html> switches @xsocial/ui's styles.css tokens, and the native window
// takes the same theme so its title bar matches (`null` hands it back to the computer). A
// failure there leaves only the title bar in the computer's theme, not worth a toast.
function apply() {
	document.documentElement.dataset.theme = shown(current);
	void safeAsync(() => getCurrentWindow().setTheme(current === "system" ? null : current));
}

// Applies the saved theme, and follows the computer's from then on while the pick is `system`.
// Called once, before the app renders.
export function startTheme() {
	apply();
	DARK.addEventListener("change", () => {
		if (current === "system") apply();
	});
}

// Switches to a theme and remembers it for the next launch.
export function setTheme(theme: Theme) {
	safe(() => localStorage.setItem(KEY, theme));
	current = theme;
	apply();
	for (const listener of listeners) listener();
}

// The picked theme, re-rendering whenever it changes.
export function useTheme(): Theme {
	return useSyncExternalStore(subscribe, () => current);
}

function subscribe(listener: () => void) {
	listeners.add(listener);
	return () => listeners.delete(listener);
}
