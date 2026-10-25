import { markerOf, type Part, partsOf, type Reference } from "@/agent/reference";

// Files sent to the agent with a message (a PDF, a deck, a spreadsheet, a text): each sits in the
// text as a chip named after it, Linear-style, as an "@" reference does, and goes with the
// message for as long as its chip is in the text. In the box, a chip names its file by an id of
// the box's own (`file:7f3a…`); sent, by its place among the message's files (`file:0`), which
// is how the app keeps them (desktop/src-tauri/src/uploads.rs) and the agent is told of them.
//
//   box:  "Summarise @[Q3 deck.pdf](file:7f3a) and @[notes.md](file:b21c)"
//   sent: "Summarise @[Q3 deck.pdf](file:0) and @[notes.md](file:1)", files [deck, notes]

// A file as the app takes it: its name, its type, its bytes in base64; mirrors `FileToSend` in
// desktop/src-tauri/src/uploads.rs.
export type FileToSend = { name: string; mediaType: string; data: string };

// A file in the box: its id there, its name, and what is sent once it is read (null meanwhile).
export type Held = { id: string; name: string; sent: FileToSend | null };

// The most files a message carries, and the most bytes each holds: 10 MB.
export const MAX_FILES = 10;
export const MAX_FILE_BYTES = 10 * 1024 * 1024;

// A file's chip: what the text keeps of it.
//
//   "7f3a", "Q3 deck.pdf" → { kind: "file", id: "7f3a", title: "Q3 deck.pdf" }
export function fileReference(id: string, name: string): Reference {
	return { kind: "file", id, title: name };
}

// The text as sent and the files that go with it: those whose chip is in the text, in the order
// the text first names them, each chip then naming its file by its place; a file named twice is
// sent once, both chips naming its one place. A file whose chip was taken out is not sent; a
// chip of no file the box holds (pasted from another message) stays as written.
//
//   "@[a.pdf](file:x) vs @[b.md](file:y), and @[a.pdf](file:x)", held x, y, z
//     → "@[a.pdf](file:0) vs @[b.md](file:1), and @[a.pdf](file:0)", files [x, y]
export function sendingFiles(
	text: string,
	held: { id: string; sent: FileToSend }[],
): { text: string; files: FileToSend[] } {
	const parts = partsOf(text);
	const named = held.filter((file) => parts.some((part) => namesFile(part, file.id)));
	const placed = [...named].sort(
		(one, other) => firstPlaceOf(parts, one.id) - firstPlaceOf(parts, other.id),
	);
	const placeOf = new Map(placed.map((file, place) => [file.id, place]));
	const sent = parts.map((part) => {
		if (part.type === "text") return part.text;
		const place = part.reference.kind === "file" ? placeOf.get(part.reference.id) : undefined;
		if (place === undefined) return markerOf(part.reference);
		return markerOf({ ...part.reference, id: String(place) });
	});
	return { text: sent.join(""), files: placed.map((file) => file.sent) };
}

// The file a sent message's chip names, by its place among the message's files; null for a chip
// of anything else, or of a place it has no file at.
//
//   file:1, files [deck, notes] → notes; file:7 → null; idea:i1 → null
export function sentFileOf<File>(reference: Reference, files: File[]): File | null {
	if (reference.kind !== "file" || !/^\d+$/.test(reference.id)) return null;
	const file = files.at(Number(reference.id));
	if (file === undefined) return null;
	return file;
}

// Whether a part of the text is the chip of the file `id`.
function namesFile(part: Part, id: string): boolean {
	return part.type === "reference" && part.reference.kind === "file" && part.reference.id === id;
}

// Where in the text the file `id`'s chip first is, by part.
function firstPlaceOf(parts: Part[], id: string): number {
	return parts.findIndex((part) => namesFile(part, id));
}

// A file read for sending: its name, its type ("application/octet-stream" when the system gives
// none) and its bytes in base64.
export async function readFile(file: File): Promise<FileToSend> {
	const bytes = new Uint8Array(await file.arrayBuffer());
	return {
		name: file.name,
		mediaType: typeOf(file),
		data: base64Of(bytes),
	};
}

function typeOf(file: File): string {
	if (file.type === "") return "application/octet-stream";
	return file.type;
}

// Bytes in base64, a chunk at a time, as `String.fromCharCode` takes only so many arguments:
// 10 MB is 320 chunks of 32 KB.
function base64Of(bytes: Uint8Array): string {
	const CHUNK = 32 * 1024;
	let binary = "";
	for (let at = 0; at < bytes.length; at += CHUNK) {
		binary += String.fromCharCode(...bytes.subarray(at, at + CHUNK));
	}
	return btoa(binary);
}

// Why each of `files` can't go with a message, when it can't: past the 10th (counting `held`, the
// files the box holds already), or over 10 MB; the others, in order.
//
// | files              | held | taken      | refused                                         |
// | ------------------ | ---- | ---------- | ----------------------------------------------- |
// | a.pdf, b.pdf       | 0    | both       | none                                            |
// | big.pdf (12 MB)    | 0    | none       | "big.pdf is over 10 MB: only smaller files go…" |
// | c.pdf              | 10   | none       | "A message carries at most 10 files…"           |
export function filesTaken(files: File[], held: number): { taken: File[]; refused: string[] } {
	const small = files.filter((file) => file.size <= MAX_FILE_BYTES);
	const big = files.filter((file) => file.size > MAX_FILE_BYTES);
	const refused = big.map(
		(file) => `${file.name} is over 10 MB: only smaller files go with a message.`,
	);
	const room = Math.max(0, MAX_FILES - held);
	if (small.length > room) {
		refused.push(`A message carries at most ${MAX_FILES} files; the rest were left out.`);
	}
	return { taken: small.slice(0, room), refused };
}
