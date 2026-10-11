import { safeAsync } from "@xsocial/common";
import { z } from "zod";

// What the service worker tells an open side panel: that it added a lead on its own (visit.ts),
// so a panel showing that profile as "not a lead yet" looks it up again.
//
//   { type: "lead-added", profile: "https://www.linkedin.com/in/jane-doe" }

const LeadAddedSchema = z.strictObject({ type: z.literal("lead-added"), profile: z.string() });

// Tells any open panel. Nothing is listening when no panel is open, which Chrome reports as an
// error; that is fine, so it is dropped.
export async function announceAdded(profile: string): Promise<void> {
	await safeAsync(() => chrome.runtime.sendMessage({ type: "lead-added", profile }));
}

// Calls `listener` with each profile the service worker adds; returns the function that stops
// listening.
export function onLeadAdded(listener: (profile: string) => void): () => void {
	const onMessage = (message: unknown) => {
		const parsed = LeadAddedSchema.safeParse(message);
		if (parsed.success) listener(parsed.data.profile);
	};
	chrome.runtime.onMessage.addListener(onMessage);
	return () => chrome.runtime.onMessage.removeListener(onMessage);
}
