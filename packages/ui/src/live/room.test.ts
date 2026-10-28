import type { LiveItem, Said, Told } from "@xsocial/common";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as Y from "yjs";

import { Room, type Wire } from "@/live/room";

// The org's object as api/src/object/live.rs runs it, small: each socket's item, the rooms'
// logs with their places, the first opener the keeper, updates relayed to the room's others,
// a compaction replacing the log up to the place it names, an emptied room forgetting its log.
class Relay {
	private seq = 0;
	private log: { seq: number; data: string }[] = [];
	private readonly sockets: Socket[] = [];

	// A desktop's socket, and the wire its room speaks through.
	connect(): Socket {
		const socket = new Socket(this);
		this.sockets.push(socket);
		return socket;
	}

	heard(from: Socket, said: Said) {
		if (said.type === "open") return this.open(from, said.item);
		if (said.type === "close") return this.leave(from);
		if (from.item === null) return;
		const item = from.item;
		if (said.type === "update") {
			this.seq += 1;
			this.log.push({ seq: this.seq, data: said.data });
			return this.relay(from, { type: "update", item, data: said.data, seq: this.seq });
		}
		if (said.type === "awareness") {
			return this.relay(from, { type: "awareness", item, data: said.data });
		}
		if (this.keeperOf() !== from) return;
		this.log = this.log.filter((row) => row.seq > said.upTo);
		this.seq += 1;
		this.log.push({ seq: this.seq, data: said.data });
	}

	// The socket drops, as a network does: its room is left.
	drop(socket: Socket) {
		this.leave(socket);
		socket.closed = true;
	}

	private open(from: Socket, item: LiveItem) {
		const first = this.room().length === 0;
		if (first) this.log = [];
		from.item = item;
		const updates = first ? [] : this.log.map((row) => row.data);
		const seq = first ? 0 : (this.log.at(-1)?.seq ?? 0);
		from.tell({ type: "opened", item, keeper: first, updates, seq });
	}

	private leave(from: Socket) {
		const item = from.item;
		if (item === null) return;
		const kept = this.keeperOf() === from;
		from.item = null;
		this.sockets.splice(this.sockets.indexOf(from), 1);
		this.sockets.push(from);
		const next = this.keeperOf();
		if (next === null) this.log = [];
		else if (kept) next.tell({ type: "keeper", item });
	}

	private relay(from: Socket, told: Told) {
		for (const socket of this.room()) if (socket !== from) socket.tell(told);
	}

	// The sockets in the room, the one there longest first: in this relay, one room.
	private room(): Socket[] {
		return this.sockets.filter((socket) => socket.item !== null && !socket.closed);
	}

	private keeperOf(): Socket | null {
		return this.room().at(0) ?? null;
	}
}

class Socket {
	item: LiveItem | null = null;
	closed = false;
	private readonly listeners = new Set<(told: Told) => void>();
	private readonly resets = new Set<() => void>();

	constructor(private readonly relay: Relay) {}

	readonly wire: Wire = {
		say: (said) => {
			if (!this.closed) this.relay.heard(this, said);
		},
		hear: (listener) => {
			this.listeners.add(listener);
			return () => this.listeners.delete(listener);
		},
		reset: (listener) => {
			this.resets.add(listener);
			return () => this.resets.delete(listener);
		},
	};

	tell(told: Told) {
		if (this.closed) return;
		for (const listener of this.listeners) listener(told);
	}

	// The socket comes back, as changes.rs reconnects: its rooms open again.
	back() {
		this.closed = false;
		for (const reset of this.resets) reset();
	}
}

const ITEM: LiveItem = { kind: "publication", id: "p1" };

// A room on `socket` whose keeper fills it with "Hiring is a team sport.", counting its fills.
function roomOn(socket: Socket, fills: { count: number }): Room {
	return new Room(ITEM, socket.wire, (doc: Y.Doc) => {
		fills.count += 1;
		doc.getText("content").insert(0, "Hiring is a team sport.");
	});
}

function textOf(room: Room): string {
	return room.doc.getText("content").toString();
}

describe("Room", () => {
	beforeEach(() => vi.useFakeTimers());
	afterEach(() => vi.useRealTimers());

	it("is filled once, by its keeper, and a newcomer catches up from the log", () => {
		const relay = new Relay();
		const fills = { count: 0 };
		const jane = roomOn(relay.connect(), fills);
		vi.advanceTimersByTime(100);
		const omar = roomOn(relay.connect(), fills);

		expect(textOf(jane)).toBe("Hiring is a team sport.");
		expect(textOf(omar)).toBe("Hiring is a team sport.");
		expect(fills.count).toBe(1);
		expect(omar.ready).toBe(true);
	});

	it("merges what two members write at once", () => {
		const relay = new Relay();
		const fills = { count: 0 };
		const jane = roomOn(relay.connect(), fills);
		vi.advanceTimersByTime(100);
		const omar = roomOn(relay.connect(), fills);

		jane.doc.getText("content").insert(0, "Yes. ");
		omar.doc.getText("content").insert(textOf(omar).length, " Always.");
		vi.advanceTimersByTime(100);

		expect(textOf(jane)).toBe("Yes. Hiring is a team sport. Always.");
		expect(textOf(omar)).toBe(textOf(jane));
	});

	it("keeps what a member wrote while its socket was away, sent as it comes back", () => {
		const relay = new Relay();
		const fills = { count: 0 };
		const janes = relay.connect();
		const jane = roomOn(janes, fills);
		vi.advanceTimersByTime(100);
		const omar = roomOn(relay.connect(), fills);

		relay.drop(janes);
		jane.doc.getText("content").insert(0, "Offline: ");
		vi.advanceTimersByTime(100);
		expect(textOf(omar)).toBe("Hiring is a team sport.");

		janes.back();
		vi.advanceTimersByTime(100);
		expect(textOf(omar)).toBe("Offline: Hiring is a team sport.");
		expect(fills.count).toBe(1);
	});

	it("passes the room on without filling it again", () => {
		const relay = new Relay();
		const fills = { count: 0 };
		const janes = relay.connect();
		roomOn(janes, fills);
		vi.advanceTimersByTime(100);
		const omar = roomOn(relay.connect(), fills);

		relay.drop(janes);
		omar.doc.getText("content").insert(0, "Still: ");
		vi.advanceTimersByTime(100);
		const lina = roomOn(relay.connect(), fills);

		expect(textOf(lina)).toBe("Still: Hiring is a team sport.");
		expect(fills.count).toBe(1);
	});

	it("compacts its log, a newcomer still reading everything", () => {
		const relay = new Relay();
		const fills = { count: 0 };
		const jane = roomOn(relay.connect(), fills);
		vi.advanceTimersByTime(100);
		const omar = roomOn(relay.connect(), fills);

		// 150 edits, each sent on its own, past the 100 the keeper compacts after.
		for (let at = 0; at < 150; at += 1) {
			omar.doc.getText("content").insert(0, "x");
			vi.advanceTimersByTime(60);
		}
		const lina = roomOn(relay.connect(), fills);

		expect(textOf(lina)).toBe(`${"x".repeat(150)}Hiring is a team sport.`);
		expect(textOf(jane)).toBe(textOf(lina));
	});

	it("forgets the cursor of a member who left", () => {
		const relay = new Relay();
		const fills = { count: 0 };
		const jane = roomOn(relay.connect(), fills);
		vi.advanceTimersByTime(100);
		const omar = roomOn(relay.connect(), fills);
		omar.awareness.setLocalStateField("user", { member: "u2", name: "omar", color: "red" });
		expect(jane.awareness.getStates().size).toBe(2);

		jane.present([]);
		expect(jane.awareness.getStates().size).toBe(1);
	});
});
