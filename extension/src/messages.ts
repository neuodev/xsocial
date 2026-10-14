import { safeAsync } from "@xsocial/common";
import { z } from "zod";

// What the service worker tells an open side panel:
//
//   { type: "lead-added", profile: "https://www.linkedin.com/in/jane-doe" }
//       it added a lead on its own (visit.ts), so a panel showing that profile as "not a lead
//       yet" looks it up again;
//   { type: "engaged" }
//       it recorded something the user made by hand on a lead's post (record.ts), so the
//       To review view reads its list again.

const LeadAddedSchema = z.strictObject({ type: z.literal("lead-added"), profile: z.string() });
const EngagedSchema = z.strictObject({ type: z.literal("engaged") });

// Tells any open panel. Nothing is listening when no panel is open, which Chrome reports as an
// error; that is fine, so it is dropped.
async function announce(message: object): Promise<void> {
	await safeAsync(() => chrome.runtime.sendMessage(message));
}

export async function announceAdded(profile: string): Promise<void> {
	await announce({ type: "lead-added", profile });
}

export async function announceEngaged(): Promise<void> {
	await announce({ type: "engaged" });
}

// Calls `listener` with each message `schema` reads; returns the function that stops listening.
function listen<T>(schema: z.ZodType<T>, listener: (message: T) => void): () => void {
	const onMessage = (message: unknown) => {
		const parsed = schema.safeParse(message);
		if (parsed.success) listener(parsed.data);
	};
	chrome.runtime.onMessage.addListener(onMessage);
	return () => chrome.runtime.onMessage.removeListener(onMessage);
}

// Calls `listener` with each profile the service worker adds; returns the function that stops
// listening.
export function onLeadAdded(listener: (profile: string) => void): () => void {
	return listen(LeadAddedSchema, (message) => listener(message.profile));
}

// Calls `listener` each time the service worker records something the user made by hand.
export function onEngaged(listener: () => void): () => void {
	return listen(EngagedSchema, () => listener());
}
