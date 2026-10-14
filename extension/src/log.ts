import { safeAsync } from "@xsocial/common";
import { type DBSchema, type IDBPDatabase, openDB } from "idb";
import { z } from "zod";

// The service worker's log: what it does, kept so it can be read after the fact (Chrome stops
// an idle service worker, and its console with it). Each entry goes to the console at once and
// to a buffer, written to IndexedDB every few seconds, or as soon as the buffer fills; the
// panel's settings export it as a file (panel/logs.tsx).
//
//   log("info", "tab-recording", { tabId: 42 })
//   → console: [tab-recording] { tabId: 42 }
//   → IndexedDB, within FLUSH_EVERY: { at: 1791000000000, level: "info", event: "tab-recording",
//                                      context: { tabId: 42 } }
//
// IndexedDB through `idb`, a thin typed wrapper over it with promises: unlike
// `chrome.storage.local`, an entry is appended without rewriting the rest, and old entries are
// dropped by a range of keys. Kept for KEEP_FOR, at most KEEP_AT_MOST entries.

export const LEVELS = ["debug", "info", "warn", "error"] as const;
export type Level = (typeof LEVELS)[number];

// What an entry says beyond its event: plain data, as IndexedDB stores it.
export type Context = Record<string, unknown>;

export const EntrySchema = z.strictObject({
	// When it happened, in milliseconds.
	at: z.number(),
	level: z.enum(LEVELS),
	// What happened, in kebab case: "tab-recording", "recorded", "record-failed".
	event: z.string(),
	context: z.record(z.string(), z.unknown()),
});
export type Entry = z.infer<typeof EntrySchema>;

// How often the buffer is written, and how full it may get before it is written at once.
const FLUSH_EVERY = 5_000;
const FLUSH_AT = 100;

// How long entries are kept, and how many at most: a week, or 20,000 entries, whichever is
// reached first.
const KEEP_FOR = 7 * 24 * 60 * 60 * 1000;
const KEEP_AT_MOST = 20_000;

const DATABASE = "xsocial-logs";
const STORE = "entries";

// The database: one store of entries, keyed by an increasing number, so the oldest come first,
// with an index on when each happened, to drop the old ones.
interface Logs extends DBSchema {
	entries: { key: number; value: Entry; indexes: { at: number } };
}

let database: Promise<IDBPDatabase<Logs>> | null = null;

function open(): Promise<IDBPDatabase<Logs>> {
	if (database === null) {
		database = openDB<Logs>(DATABASE, 1, {
			upgrade(db) {
				const store = db.createObjectStore(STORE, { autoIncrement: true });
				store.createIndex("at", "at");
			},
		});
	}
	return database;
}

const buffer: Entry[] = [];
let timer: ReturnType<typeof setTimeout> | null = null;
// The flush under way, so two never write at once.
let writing: Promise<void> = Promise.resolve();

// Logs one entry: to the console now, and to IndexedDB with the next flush.
export function log(level: Level, event: string, context: Context = {}): void {
	console[level](`[${event}]`, context);
	buffer.push({ at: Date.now(), level, event, context });
	if (buffer.length >= FLUSH_AT) {
		void flush();
		return;
	}
	if (timer === null) timer = setTimeout(() => void flush(), FLUSH_EVERY);
}

// Writes the buffer to IndexedDB, then drops what is too old or too many. A failure is only
// said in the console: there is nowhere else to say it, and the entries are lost with it.
export function flush(): Promise<void> {
	if (timer !== null) clearTimeout(timer);
	timer = null;
	const entries = buffer.splice(0);
	writing = writing.then(async () => {
		if (entries.length === 0) return;
		const written = await safeAsync(async () => {
			const db = await open();
			const tx = db.transaction(STORE, "readwrite");
			await Promise.all([...entries.map((entry) => tx.store.add(entry)), tx.done]);
			await trimLogs({ now: Date.now(), keepFor: KEEP_FOR, keepAtMost: KEEP_AT_MOST });
		});
		if (written.errored()) console.error("Could not write the log:", written.error().message);
	});
	return writing;
}

// Drops the entries older than `keepFor`, then the oldest beyond `keepAtMost` (KEEP_FOR and
// KEEP_AT_MOST, as `flush` calls it). Keys only grow, so each drop is one range of keys up to
// the newest one to go.
//
//   30,000 entries, none older than a week → the oldest 10,000 dropped
//   a week-old entry at key 7              → keys up to 7 dropped
export async function trimLogs({
	now,
	keepFor,
	keepAtMost,
}: {
	now: number;
	keepFor: number;
	keepAtMost: number;
}): Promise<void> {
	const db = await open();
	const old = await db.getAllKeysFromIndex(STORE, "at", IDBKeyRange.upperBound(now - keepFor));
	const lastOld = old.at(-1);
	if (lastOld !== undefined) await db.delete(STORE, IDBKeyRange.upperBound(lastOld));
	const extra = (await db.count(STORE)) - keepAtMost;
	if (extra <= 0) return;
	const lastExtra = (await db.getAllKeys(STORE, null, extra)).at(-1);
	if (lastExtra !== undefined) await db.delete(STORE, IDBKeyRange.upperBound(lastExtra));
}

// Every entry kept, oldest first; one that no longer reads as an entry is skipped.
export async function readLogs(): Promise<Entry[]> {
	const stored = await (await open()).getAll(STORE);
	return stored.flatMap((entry) => {
		const parsed = EntrySchema.safeParse(entry);
		return parsed.success ? [parsed.data] : [];
	});
}

export async function countLogs(): Promise<number> {
	return (await open()).count(STORE);
}

export async function clearLogs(): Promise<void> {
	await (await open()).clear(STORE);
}

// The entries as a file to export: one JSON entry per line (JSON Lines), readable as text and
// line by line by any tool.
//
//   [{ at: 1, level: "info", event: "worker-started", context: {} }]
//   → '{"at":1,"level":"info","event":"worker-started","context":{}}\n'
export function toJsonLines(entries: Entry[]): string {
	return entries.map((entry) => `${JSON.stringify(entry)}\n`).join("");
}

// The message the panel sends to have the service worker write its buffer before an export,
// so the last few seconds are in it.
const FlushSchema = z.strictObject({ type: z.literal("flush-logs") });

// In the service worker: answers the panel's flush request once the buffer is written.
export function serveFlush(): void {
	chrome.runtime.onMessage.addListener((message, _sender, respond) => {
		if (!FlushSchema.safeParse(message).success) return false;
		void flush().then(() => respond(true));
		// Kept open for the answer, which comes once the buffer is written.
		return true;
	});
}

// In the panel: asks the service worker to write its buffer. A worker that is asleep has an
// empty buffer, and one that does not answer has nothing to add, so either is fine.
export async function requestFlush(): Promise<void> {
	await safeAsync(() => chrome.runtime.sendMessage({ type: "flush-logs" }));
}
