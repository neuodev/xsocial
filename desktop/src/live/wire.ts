import { listen } from "@tauri-apps/api/event";
import { type Presence, PresenceSchema, safe, safeAsync, ToldSchema } from "@xsocial/common";
import { takingTurns, type Wire } from "@xsocial/ui";
import { z } from "zod";

import { api } from "@/api";

// The window's rooms' way to the org's object (`Wire`, @xsocial/ui's live/room.ts): what an
// editor says goes through the app (`say`, src-tauri/src/live.rs) to the org's socket; what the
// object tells comes back as the app's events, each parsed strictly, one that doesn't read
// dropped:
//
//   monitor-live        an item's room told something (opened, an update, a cursor, keeper)
//   monitor-live-reset  the socket came back: every room opens again
//   monitor-presence    who has what open, the whole org (`hearPresence`)
//
// Saying is quiet: a message lost (the app going) costs the others a moment of this one's
// edits, which the next update or the socket coming back carries anyway.
export const wire: Wire = {
	say: (said) => {
		void safeAsync(() => api.say(said));
	},
	hear: (listener) =>
		stopping(
			listen<unknown>("monitor-live", (event) => {
				const told = ToldSchema.safeParse(event.payload);
				if (told.success) listener(told.data);
			}),
		),
	reset: (listener) => stopping(listen("monitor-live-reset", () => listener())),
};

// Each room's own way onto `wire`, the window's rooms taking turns on its socket, which has one
// item open at a time (@xsocial/ui's live/turns.ts): a ref's peek over an issue's page has it
// while open. `const { wire, done } = roomWire()`, `done` once the room closed.
export const roomWire = takingTurns(wire);

// Who has what open, the whole org, told as it changes; what it returns stops it.
export function hearPresence(listener: (members: Presence[]) => void): () => void {
	return stopping(
		listen<unknown>("monitor-presence", (event) => {
			const members = z.array(PresenceSchema).safeParse(event.payload);
			if (members.success) listener(members.data);
		}),
	);
}

// A stop for a listener Tauri is still making: called before it is made, it stops it once it is.
function stopping(made: Promise<() => void>): () => void {
	return () => {
		void made.then((stop) => safe(stop));
	};
}
