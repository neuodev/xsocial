import { z } from "zod";

// The extension's own settings, changed on the panel's settings page and read by the service
// worker. They live in chrome.storage.local, so they last across browser restarts but stay on
// this computer, and each copy of the extension (channel.ts) keeps its own.

const SettingsSchema = z.strictObject({
	// Add the person of every LinkedIn profile or Apollo person page you open as a lead, without
	// a click (visit.ts).
	autoAdd: z.boolean(),
});
export type Settings = z.infer<typeof SettingsSchema>;

// What a copy starts with, before anything is saved.
export const DEFAULTS: Settings = { autoAdd: false };

const KEY = "settings";

// The settings in what storage holds: the defaults when nothing was saved yet, or when what was
// saved no longer fits (written by an older version with other settings).
//
//   settingsFrom(undefined)                → { autoAdd: false }
//   settingsFrom({ autoAdd: true })        → { autoAdd: true }
//   settingsFrom({ autoAdd: "yes" })       → { autoAdd: false }
export function settingsFrom(stored: unknown): Settings {
	const parsed = SettingsSchema.safeParse(stored);
	if (!parsed.success) return DEFAULTS;
	return parsed.data;
}

export async function loadSettings(): Promise<Settings> {
	const stored = await chrome.storage.local.get(KEY);
	return settingsFrom(stored[KEY]);
}

export async function saveSettings(settings: Settings): Promise<void> {
	await chrome.storage.local.set({ [KEY]: settings });
}

// Calls `listener` with the new settings whenever they are saved, from the panel or anywhere
// else; returns the function that stops listening.
export function watchSettings(listener: (settings: Settings) => void): () => void {
	const onChanged = (changes: Record<string, chrome.storage.StorageChange>, area: string) => {
		const change = changes[KEY];
		if (area !== "local" || !change) return;
		listener(settingsFrom(change.newValue));
	};
	chrome.storage.onChanged.addListener(onChanged);
	return () => chrome.storage.onChanged.removeListener(onChanged);
}
