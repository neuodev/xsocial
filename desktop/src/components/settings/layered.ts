import type { Layer, NewLayer } from "@/api";

// A repository's layers as Settings' list shows and changes them (layers.tsx), and each change it
// makes to them before the app answers: pure, so the optimistic list (AGENTS.md, React) is
// tested apart from the screen. A change gives the whole list anew, as it is then saved whole.

// A layer as shown: its key in the list (its id, or one made for a layer just added and not yet
// saved), its id once saved (null till then), its name and its description (markdown).
export type Line = { key: string; id: string | null; name: string; description: string };

// The most layers a repository has (core's `layers::MAX_LAYERS`).
export const MAX_LAYERS = 12;

// The longest description, in characters (core's `layers::MAX_DESCRIPTION_CHARS`).
export const MAX_DESCRIPTION = 300;

// The layers as the app answered them, as the list shows them, each keyed by its id.
export function linesOf(layers: Layer[]): Line[] {
	return layers.map((layer) => ({ ...layer, key: layer.id }));
}

// The list as it is saved: each kept layer by its id, a new one without.
//
//   [{ key: "l1", id: "l1", name: "Schema" }, { key: "new-1", id: null, name: "Docs" }]
//   → [{ id: "l1", name: "Schema", … }, { name: "Docs", … }]
export function savedOf(lines: Line[]): NewLayer[] {
	return lines.map(({ id, name, description }) => {
		if (id === null) return { name, description };
		return { id, name, description };
	});
}

// `lines` with a new layer after them, keyed `key` until it is saved.
//
//   [Schema], Docs → [Schema, Docs]
export function added(
	lines: Line[],
	layer: { key: string; name: string; description: string },
): Line[] {
	return [...lines, { ...layer, id: null }];
}

// `lines` with the layer `key` changed as `change` says (its name, its description), in place.
//
//   [Schema, UI], UI → { name: "Web" } → [Schema, Web]
export function changed(
	lines: Line[],
	key: string,
	change: Partial<Pick<Line, "name" | "description">>,
): Line[] {
	return lines.map((line) => {
		if (line.key !== key) return line;
		return { ...line, ...change };
	});
}

// `lines` without the layer `key`, the others in their order.
export function removed(lines: Line[], key: string): Line[] {
	return lines.filter((line) => line.key !== key);
}

// `lines` with the layer `from` moved to where the layer `to` is, as a drag drops it: the
// others shift up or down by one. Unchanged when either isn't there.
//
// | lines      | from | to | result     |
// | ---------- | ---- | -- | ---------- |
// | [A, B, C]  | C    | A  | [C, A, B]  |
// | [A, B, C]  | A    | C  | [B, C, A]  |
// | [A, B, C]  | A    | Z  | [A, B, C]  |
export function moved(lines: Line[], from: string, to: string): Line[] {
	const start = lines.findIndex((line) => line.key === from);
	const end = lines.findIndex((line) => line.key === to);
	if (start === -1 || end === -1) return lines;
	const rest = lines.filter((line) => line.key !== from);
	return [...rest.slice(0, end), ...lines.slice(start, start + 1), ...rest.slice(end)];
}
