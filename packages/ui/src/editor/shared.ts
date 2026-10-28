import Collaboration from "@tiptap/extension-collaboration";
import CollaborationCaret from "@tiptap/extension-collaboration-caret";
import type { Schema } from "@tiptap/pm/model";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { Extension, type Extensions, type JSONContent } from "@tiptap/react";
import { prosemirrorJSONToYXmlFragment } from "@tiptap/y-tiptap";
import type { Awareness } from "y-protocols/awareness";
import type * as Y from "yjs";

// An editor's part of an item's shared copy (live/room.ts), which the members with the item open
// write at once, Yjs merging every keystroke: a field's (field.tsx: a post's text, a title) or a
// page's (editor.tsx: an idea's text, an issue's description). Each other member's caret and
// selection is drawn in their avatar's colour, Linear's: their name over the caret as it
// appears or moves, fading a few seconds after it rests (styles.css, `.remote-caret.recent`),
// so it never sits over the text while they read:
//
//   Hiring is a team sport.|      ← this member's caret, the drawn bar
//   Most teams| know it.          ← Omar's, in his colour, "omar" over it while he types
//   Most teams| know it.          ← resting: his caret alone

// Who writes in a shared editor, for the others' editors: their member id, the name over their
// caret and its colour (their avatar's, `tintColorOf`).
export type Writer = { member: string; name: string; color: string };

// An editor's part of a room's copy: the room's document and awareness, the part's name
// ("content", "body"), whether the room caught up, and who writes here.
export type Shared = {
	doc: Y.Doc;
	awareness: Awareness;
	field: string;
	ready: boolean;
	writer: Writer;
};

// A shared editor's extensions: its part of the room's copy, and the other members' carets and
// selections from the room's awareness, this member's own put there as `writer` (with their
// member id, for the room to forget them as they leave). None for an editor of its own.
export function sharing(shared: Shared | undefined): Extensions {
	if (shared === undefined) return [];
	return [
		Collaboration.configure({ fragment: shared.doc.getXmlFragment(shared.field) }),
		CollaborationCaret.configure({
			provider: { awareness: shared.awareness },
			user: shared.writer,
			render: caretOf,
			selectionRender: (user: Record<string, unknown>) => ({
				class: "remote-selection",
				style: `--remote: ${colorOf(user)}`,
			}),
		}),
		namesShown(shared.awareness),
	];
}

// Shows a member's name again over their caret each time it moves (their cursor changed in
// the room's awareness), for it to fade once more after it rests. The caret is redrawn by then
// (its plugin heard the change first), or reused, its name shown again by restarting its fade.
function namesShown(awareness: Awareness) {
	return Extension.create({
		name: "remoteNames",
		addProseMirrorPlugins() {
			return [
				new Plugin({
					key: new PluginKey("remoteNames"),
					view: (view) => {
						const moved = ({ added, updated }: { added: number[]; updated: number[] }) => {
							const states = awareness.getStates();
							for (const client of [...added, ...updated]) {
								const member = memberOf(states.get(client));
								if (member !== null) showName(view.dom, member);
							}
						};
						awareness.on("change", moved);
						return { destroy: () => awareness.off("change", moved) };
					},
				}),
			];
		},
	});
}

// Restarts the fade of `member`'s name over each of their carets in `editor`, once it has drawn
// them: the class taken off, then put back after a reflow, which starts its animation anew.
function showName(editor: HTMLElement, member: string) {
	requestAnimationFrame(() => {
		for (const caret of editor.querySelectorAll<HTMLElement>(".remote-caret")) {
			if (caret.dataset.member !== member) continue;
			caret.classList.remove(RECENT);
			void caret.offsetWidth;
			caret.classList.add(RECENT);
		}
	});
}

// A caret's class while its name shows (styles.css): put on as it is drawn, and as it moves.
const RECENT = "recent";

// The member an awareness state's user is (`Writer`'s `member`); null for one naming none.
function memberOf(state: unknown): string | null {
	if (typeof state !== "object" || state === null || !("user" in state)) return null;
	const { user } = state;
	if (typeof user !== "object" || user === null || !("member" in user)) return null;
	if (typeof user.member !== "string") return null;
	return user.member;
}

// Fills `field`, a part of a room's copy, with `content`, a document of `schema`'s blocks.
export function fillWith(doc: Y.Doc, field: string, schema: Schema, content: JSONContent) {
	prosemirrorJSONToYXmlFragment(schema, content, doc.getXmlFragment(field));
}

// Replaces what `field` holds with `content`, as one change of the copy: what an outside edit
// (Claude's update of the item) becomes in the room, the keeper's to make. The members' carets
// stay at their places, as near as the new text allows.
export function replaceWith(doc: Y.Doc, field: string, schema: Schema, content: JSONContent) {
	doc.transact(() => {
		const part = doc.getXmlFragment(field);
		part.delete(0, part.length);
		fillWith(doc, field, schema, content);
	});
}

// Another member's caret: a bar in their colour, taking no width (so the text never moves for
// it), their name over it. styles.css, `.remote-caret`.
//
// The name reads in its own direction, isolated (`<bdi>`), which also keeps it out of its
// line's: a line takes its direction from its first letter (each block is `dir="auto"`,
// direction.ts), and the browser skips a `<bdi>`. Without it, "omar" at the start of an Arabic
// line was its first letter, and turned the whole line left to right. The tag round it still
// hangs as its line reads, from the caret into the line (left of it in an Arabic one).
function caretOf(user: Record<string, unknown>): HTMLElement {
	const caret = document.createElement("span");
	caret.className = `remote-caret ${RECENT}`;
	caret.style.setProperty("--remote", colorOf(user));
	if (typeof user.member === "string") caret.dataset.member = user.member;
	if (typeof user.name !== "string") return caret;
	const name = document.createElement("span");
	name.className = "remote-caret-name";
	const text = document.createElement("bdi");
	text.textContent = user.name;
	name.append(text);
	caret.append(name);
	return caret;
}

// A member's colour, as their awareness carries it (`Writer`); the ink for one that carries none.
function colorOf(user: Record<string, unknown>): string {
	if (typeof user.color === "string") return user.color;
	return "var(--color-ink)";
}
