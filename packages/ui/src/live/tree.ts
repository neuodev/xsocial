import * as Y from "yjs";

// A JSON document shared in a room's copy (room.ts) as a tree of Yjs types, so the members who
// have it open edit it at once and every edit merges: an object is a `Y.Map` (each key its own),
// a list a `Y.Array` (an item added by one member and one removed by another both hold), a text
// a `Y.Text` (two members typing in one text both stay, letter by letter); a number, a choice, a
// yes or no and nothing (null) are values, the last one set holding. A strategy is one: its
// sections, its lists of audiences and pillars, their names and lines.
//
//   { positioning: { oneLiner: "Payroll for…" }, audiences: [{ name: "CTOs" }] }
//     → Y.Map { positioning: Y.Map { oneLiner: Y.Text }, audiences: Y.Array [Y.Map { name: Y.Text }] }
//
// A form changes it as it changes its JSON: `writeTree(map, before, after)` writes into the tree
// what differs between the two, and only that, so what another member changed elsewhere meanwhile
// stays. `treeOf(map)` reads it back as JSON, for the form's schema to read.

// An object of JSON, by its keys: `{ role: "CTO" }`.
type Fields = { [key: string]: unknown };

// Fills `map`, empty, with `document`'s keys: what the room's keeper does, once.
export function fillTree(map: Y.Map<unknown>, document: object) {
	for (const [key, value] of Object.entries(document)) map.set(key, typeOf(value));
}

// The tree as JSON: its maps as objects, its arrays as lists, its texts as strings.
export function treeOf(map: Y.Map<unknown>): unknown {
	return map.toJSON();
}

// Writes into `map` what changed from `before` to `after`, a document as a form held it before
// and after a change, as one change of the copy. A key, an item or a text that changed is
// written; what didn't is left, as another member may have changed it meanwhile.
//
// | before → after                          | written                                |
// | --------------------------------------- | -------------------------------------- |
// | oneLiner "Payroll" → "Payroll for SMEs" | " for SMEs" put in the text at 7       |
// | audiences [a, b] → [a, b, c]            | c put in the list at 2                 |
// | audiences [a, b, c] → [a, c]            | the list's item 1 taken out            |
// | share 40 → 50                           | share set to 50                        |
// | role null → "CTO"                       | role set to a new text "CTO"           |
export function writeTree(map: Y.Map<unknown>, before: object, after: object) {
	const write = () => writeMap(map, fieldsOf(before), fieldsOf(after));
	if (map.doc === null) write();
	else map.doc.transact(write);
}

// An object's keys, each written where it changed, those gone taken out.
function writeMap(map: Y.Map<unknown>, before: Fields, after: Fields) {
	for (const key of Object.keys(before)) if (!(key in after)) map.delete(key);
	for (const [key, value] of Object.entries(after)) {
		const was = before[key];
		if (!(key in before) || !same(was, value)) {
			writeAt(map.get(key), was, value, (fresh) => map.set(key, fresh));
		}
	}
}

// Writes `after` over `before` into `node`, the tree's node for it: into it, when both are of
// its kind (a text into its text, an object into its map, a list into its array); else `set`
// puts a new node in its place.
function writeAt(node: unknown, before: unknown, after: unknown, set: (fresh: unknown) => void) {
	if (typeof before === "string" && typeof after === "string" && node instanceof Y.Text) {
		return writeText(node, before, after);
	}
	if (isObject(before) && isObject(after) && node instanceof Y.Map) {
		return writeMap(node, fieldsOf(before), fieldsOf(after));
	}
	if (Array.isArray(before) && Array.isArray(after) && node instanceof Y.Array) {
		return writeArray(node, before, after);
	}
	set(typeOf(after));
}

// A text's change as the letters typed or taken out between what stayed at its start and its
// end: "Payroll" → "Payroll for SMEs" puts " for SMEs" at 7. Where the tree's text no longer
// holds `before` (another member typed in it meanwhile), its own length bounds the change.
function writeText(text: Y.Text, before: string, after: string) {
	const { at, removed, added } = changeOf(before, after);
	const start = Math.min(at, text.length);
	if (removed > 0) text.delete(start, Math.min(removed, text.length - start));
	if (added !== "") text.insert(start, added);
}

// A list's change: what stayed at its start and its end left; between, each item written into
// its own when as many came as went (an audience's name edited), else those that went taken out
// and those that came put in (one added, one removed).
//
//   [a, b, c] → [a, B, c]   item 1 written into
//   [a, b] → [a, b, c]      c put in at 2
//   [a, b, c] → [a, c]      item 1 taken out
function writeArray(array: Y.Array<unknown>, before: unknown[], after: unknown[]) {
	let start = 0;
	while (start < before.length && start < after.length && sameAt(before, after, start, start)) {
		start += 1;
	}
	let end = 0;
	while (
		end < before.length - start &&
		end < after.length - start &&
		sameAt(before, after, before.length - 1 - end, after.length - 1 - end)
	) {
		end += 1;
	}
	const went = before.slice(start, before.length - end);
	const came = after.slice(start, after.length - end);
	if (went.length === came.length) {
		for (const [offset, value] of came.entries()) {
			writeItem(array, start + offset, went.at(offset), value);
		}
		return;
	}
	const from = Math.min(start, array.length);
	array.delete(from, Math.min(went.length, array.length - from));
	array.insert(from, came.map(typeOf));
}

// Writes item `at` of a list into the tree's item there, or puts it at the end when the tree's
// list is shorter (another member took items out meanwhile).
function writeItem(array: Y.Array<unknown>, at: number, before: unknown, after: unknown) {
	if (at >= array.length) {
		array.push([typeOf(after)]);
		return;
	}
	writeAt(array.get(at), before, after, (fresh) => {
		array.delete(at, 1);
		array.insert(at, [fresh]);
	});
}

// The change from `before` to `after` as one span: where it starts, how many letters it takes
// out, and what it puts in: "Payroll" → "Payroll for SMEs" is at 7, 0 out, " for SMEs" in;
// "abcd" → "axd" is at 1, 2 out, "x" in.
export function changeOf(
	before: string,
	after: string,
): { at: number; removed: number; added: string } {
	let at = 0;
	while (at < before.length && at < after.length && before.charAt(at) === after.charAt(at)) {
		at += 1;
	}
	let tail = 0;
	while (
		tail < before.length - at &&
		tail < after.length - at &&
		before.charAt(before.length - 1 - tail) === after.charAt(after.length - 1 - tail)
	) {
		tail += 1;
	}
	return { at, removed: before.length - at - tail, added: after.slice(at, after.length - tail) };
}

// A JSON value as the tree's node: a text a `Y.Text`, an object a `Y.Map`, a list a `Y.Array`,
// anything else (a number, true or false, null) as it is.
function typeOf(value: unknown): unknown {
	if (typeof value === "string") return new Y.Text(value);
	if (Array.isArray(value)) {
		const array = new Y.Array<unknown>();
		array.push(value.map(typeOf));
		return array;
	}
	if (isObject(value)) {
		const map = new Y.Map<unknown>();
		for (const [key, each] of Object.entries(value)) map.set(key, typeOf(each));
		return map;
	}
	return value;
}

function isObject(value: unknown): value is object {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

// An object's keys and values, as JSON reads them.
function fieldsOf(value: object): Fields {
	return Object.fromEntries(Object.entries(value));
}

// Whether item `i` of `a` and item `j` of `b` say the same.
function sameAt(a: unknown[], b: unknown[], i: number, j: number): boolean {
	return same(a.at(i), b.at(j));
}

// Whether two JSON values say the same: [1, "a"] and [1, "a"] do.
function same(a: unknown, b: unknown): boolean {
	return JSON.stringify(a) === JSON.stringify(b);
}
