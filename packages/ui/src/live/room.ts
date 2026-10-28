import type { LiveItem, Presence, Said, Told } from "@xsocial/common";
import {
	Awareness,
	applyAwarenessUpdate,
	encodeAwarenessUpdate,
	removeAwarenessStates,
} from "y-protocols/awareness";
import * as Y from "yjs";

// An item's shared copy, as the members with it open edit it at once (docs/live.md): a Yjs
// document, every editor of the item bound to a part of it (editor/field.tsx), and its
// awareness, each member's cursor. It speaks to the org's object through a `Wire` (the app's,
// desktop/src/live/wire.ts; a fake one in tests), never reading what the object relays:
//
//   open i1 ──> opened {keeper, updates, seq}   catch up from the log, then:
//     the keeper fills an empty room from the saved item (`fill`), once for the room
//     each edit here ──> update (merged every 50 ms)       ──> the room's others
//     each edit there <── update {seq}                     applied, counted
//     the cursor here ──> awareness                         drawn in theirs
//   the socket back ──> open i1 again, and the whole copy sent (what was written meanwhile)
//   every 100 updates the keeper compacts the log, up to the last place it was told
//
// Nothing written before the room is caught up goes out on its own: once caught up, a copy
// that already held something (written meanwhile, or kept from before the socket came back)
// is sent whole, which holds it.

// How the room reaches the org's object: what it says, what it hears of its item, and that
// the socket came back (its rooms forgotten there). `hear` and `reset` return their unsubscribe.
export type Wire = {
	say: (said: Said) => void;
	hear: (listener: (told: Told) => void) => () => void;
	reset: (listener: () => void) => () => void;
};

// Fills an empty copy from the saved item, its fields' parts (`fillShared`): the keeper's.
export type Fill = (doc: Y.Doc) => void;

// What the room applies from the others is marked with this origin, so it isn't sent back.
const REMOTE = "remote";

// How long edits gather before they go out, as one merged update: a word typed is one message.
const SEND_EVERY_MS = 50;

// How many updates the keeper takes in or sends before it compacts the log.
const COMPACT_AFTER = 100;

// Whether a room's copy was filled from the saved item: a key of its `meta` map, set with the
// filling, so a later keeper never fills it again.
const FILLED = "filled";

export class Room {
	readonly doc = new Y.Doc();
	readonly awareness: Awareness;
	// Whether it caught up since it last (re)opened: until then its edits wait.
	private caught = false;
	private keeper = false;
	// The log's last place it was told, for the keeper's compaction.
	private seen = 0;
	private counted = 0;
	private pending: Uint8Array[] = [];
	private sending: ReturnType<typeof setTimeout> | null = null;
	private readonly stops: (() => void)[];
	private readonly listeners = new Set<() => void>();

	constructor(
		readonly item: LiveItem,
		private readonly wire: Wire,
		// Fills an empty copy from the saved item: the keeper calls it, once for the room.
		private readonly fill: Fill,
	) {
		this.awareness = new Awareness(this.doc);
		this.doc.on("update", this.edited);
		this.awareness.on("update", this.pointed);
		this.stops = [wire.hear(this.heard), wire.reset(this.open)];
		this.open();
	}

	// Whether it has caught up with the room: its editors are made editable then.
	get ready(): boolean {
		return this.caught;
	}

	// Whether this window keeps the room: it alone takes an outside edit into the copy.
	get keeps(): boolean {
		return this.caught && this.keeper;
	}

	// Calls `listener` whenever `ready` may have changed; what it returns stops that.
	watch(listener: () => void): () => void {
		this.listeners.add(listener);
		return () => this.listeners.delete(listener);
	}

	// Leaves the room: what waits goes out first, then this member's cursor leaves the others'
	// editors, and the object is told.
	close() {
		this.send();
		this.awareness.setLocalState(null);
		this.wire.say({ type: "close" });
		for (const stop of this.stops) stop();
		if (this.sending !== null) clearTimeout(this.sending);
		this.listeners.clear();
		this.awareness.destroy();
		this.doc.destroy();
	}

	// Forgets the cursors of the members no longer here: `members` is who has what open, the
	// whole org (`monitor-presence`). Their awareness would linger until it timed out (30 s).
	present(members: Presence[]) {
		const here = new Set(
			members.filter((each) => same(each.item, this.item)).map((each) => each.member),
		);
		const gone = [...this.awareness.getStates()]
			.filter(([client, state]) => client !== this.doc.clientID && !isHere(here, state))
			.map(([client]) => client);
		if (gone.length > 0) removeAwarenessStates(this.awareness, gone, REMOTE);
	}

	// (Re)opens the room: at first, and as the socket comes back, its rooms forgotten there.
	private readonly open = () => {
		this.caught = false;
		this.tell();
		this.wire.say({ type: "open", item: this.item });
	};

	// What the object told the room; what is of another item (closed meanwhile) is ignored.
	private readonly heard = (told: Told) => {
		if (!same(told.item, this.item)) return;
		if (told.type === "opened") return this.caughtUp(told.updates, told.seq, told.keeper);
		if (told.type === "update") {
			Y.applyUpdate(this.doc, decode(told.data), REMOTE);
			this.seen = Math.max(this.seen, told.seq);
			return this.count();
		}
		if (told.type === "awareness") {
			return applyAwarenessUpdate(this.awareness, decode(told.data), REMOTE);
		}
		this.keeper = true;
		this.filled();
	};

	// Catches up from the room's log: a copy that held something before (written while it
	// caught up, or kept since before the socket came back) is sent whole, which holds what the
	// room may lack; the keeper fills an empty room; the cursor is told.
	private caughtUp(updates: string[], seq: number, keeper: boolean) {
		const held = this.doc.store.clients.size > 0;
		for (const update of updates) Y.applyUpdate(this.doc, decode(update), REMOTE);
		this.seen = seq;
		this.keeper = keeper;
		this.caught = true;
		this.pending = [];
		if (held) this.wire.say({ type: "update", data: encode(Y.encodeStateAsUpdate(this.doc)) });
		if (keeper) this.filled();
		this.point();
		this.tell();
	}

	// Fills the copy from the saved item, unless it was already: the keeper's, once.
	private filled() {
		const meta = this.doc.getMap("meta");
		if (meta.get(FILLED) === true) return;
		this.doc.transact(() => {
			this.fill(this.doc);
			meta.set(FILLED, true);
		});
	}

	// An edit to the copy: one of the others' (applied, not sent back), or this member's,
	// gathered for `SEND_EVERY_MS` and sent as one; waiting while the room isn't caught up.
	private readonly edited = (update: Uint8Array, origin: unknown) => {
		if (origin === REMOTE || !this.caught) return;
		this.pending.push(update);
		if (this.sending === null) this.sending = setTimeout(() => this.send(), SEND_EVERY_MS);
	};

	// Sends what was gathered, merged into one update.
	private send() {
		this.sending = null;
		if (this.pending.length === 0 || !this.caught) return;
		const merged = Y.mergeUpdates(this.pending);
		this.pending = [];
		this.wire.say({ type: "update", data: encode(merged) });
		this.count();
	}

	// One more update in the log; the keeper compacts it every `COMPACT_AFTER`, up to the last
	// place it was told (those after it may not have reached it yet: they stay).
	private count() {
		this.counted += 1;
		if (!this.keeper || this.counted < COMPACT_AFTER) return;
		this.counted = 0;
		const data = encode(Y.encodeStateAsUpdate(this.doc));
		this.wire.say({ type: "compact", data, upTo: this.seen });
	}

	// This member's cursor changed (or renewed, every 15 s, which keeps it alive in the others'
	// editors): told once caught up. The others' are applied, not sent back.
	private readonly pointed = (
		{ added, updated, removed }: { added: number[]; updated: number[]; removed: number[] },
		origin: unknown,
	) => {
		if (origin === REMOTE || !this.caught) return;
		const mine = [...added, ...updated, ...removed].includes(this.doc.clientID);
		if (mine) this.point();
	};

	// Tells this member's cursor.
	private point() {
		const data = encode(encodeAwarenessUpdate(this.awareness, [this.doc.clientID]));
		this.wire.say({ type: "awareness", data });
	}

	private tell() {
		for (const listener of this.listeners) listener();
	}
}

// Whether two items are the same: of one kind, with one id.
function same(a: LiveItem, b: LiveItem): boolean {
	return a.kind === b.kind && a.id === b.id;
}

// Whether an awareness state is of a member among `here`; one naming no member (none of the
// app's editors makes such a state) is no one's, and goes.
function isHere(here: Set<string>, state: unknown): boolean {
	const member = memberOf(state);
	return member !== null && here.has(member);
}

// The member an awareness state is of (field.tsx's caret puts `user.member` in it); null for
// one that names none.
function memberOf(state: unknown): string | null {
	if (typeof state !== "object" || state === null || !("user" in state)) return null;
	const { user } = state;
	if (typeof user !== "object" || user === null || !("member" in user)) return null;
	if (typeof user.member !== "string") return null;
	return user.member;
}

// Bytes as base64, as the socket's JSON carries them: [1, 2] → "AQI=".
export function encode(bytes: Uint8Array): string {
	let text = "";
	for (const byte of bytes) text += String.fromCharCode(byte);
	return btoa(text);
}

// Base64 back to bytes: "AQI=" → [1, 2].
export function decode(text: string): Uint8Array {
	return Uint8Array.from(atob(text), (character) => character.charCodeAt(0));
}
