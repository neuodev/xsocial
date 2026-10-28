import {
	fillPage,
	fillShared,
	pageMarkdown,
	type Room,
	replacePage,
	replaceShared,
	type Shared,
} from "@xsocial/ui";
import { useEffect, useRef } from "react";

import { isOutside, keepSave, type Live, sharedOf } from "@/live/item";

// A text of an item written live (item.ts), shared by the editors of everyone with the item
// open: its page (an idea's text, a description, a ref's note: @xsocial/ui's `MarkdownEditor`)
// or one of its lines (a title, a name, a summary: `TextEditor`, format "line"). The editor
// tells it what is written (`wrote`) and what goes out to be saved (`saving`); it takes an
// outside edit (Claude's) into the copy, as the item read again comes with a text the room
// neither holds nor saved. One room holds every text of its item, each a part of its copy:
//
//   const live = useLive(item, (doc) => { fillText(doc, TITLE, "line", issue.title); … });
//   const title = useLiveText(live, { part: TITLE, format: "line", saved: issue.title });
//   <TextEditor shared={title.shared} onChange={(text) => { title.wrote(text); save(text); }} … />
//   save: title.saving(text), then api.updateIssue(…)
export type LiveText = {
	// Its part of the room's copy, for the editor; none until the room is known.
	shared: Shared | undefined;
	// What the editor holds now, as its `onChange` says it.
	wrote: (text: string) => void;
	// A text on its way to be saved: noted as the room's own before it goes.
	saving: (text: string) => void;
	// Puts `text` in the copy in place of what it holds, for everyone: a title emptied and left,
	// back to what was saved.
	put: (text: string) => void;
};

// How a part is written: a page of markdown, or one line.
export type TextFormat = "page" | "line";

// The parts of an item's copy that hold its texts.
export const PAGE = "page";
export const TITLE = "title";
export const SUMMARY = "summary";

// Fills `part` of an empty copy with `value`: the keeper's, as the room starts (`useLive`'s fill).
export function fillText(doc: Room["doc"], part: string, format: TextFormat, value: string) {
	if (format === "page") fillPage(doc, part, value);
	else fillShared(doc, part, "line", value);
}

// The text `part` of the item in `live`'s room, `saved` as last read.
export function useLiveText(
	live: Live | null,
	{ part, format, saved }: { part: string; format: TextFormat; saved: string },
): LiveText {
	const room = live === null ? null : live.room;
	const ready = live?.ready === true;
	// What the editor holds now; null until it says.
	const written = useRef<string | null>(null);

	// The item read again, by the keeper: a text no window of the room holds or saved came from
	// outside, and replaces the copy's. A page is compared both as saved and as a page writes it:
	// as a page writes it, a text saved as written elsewhere isn't taken for an edit ("* a" is
	// "- a"); as saved, the room's own save is known for its own even when a page reads it back
	// otherwise. Taken for an edit, it would replace the copy (every caret thrown to its end) and
	// be saved again, read back otherwise again, in a loop: a code block in a numbered item, read
	// with a space more each time, crept to the right every second.
	useEffect(() => {
		if (room === null || !ready || !room.keeps || written.current === null) return;
		const now = written.current;
		const theirs = format === "page" ? [saved, pageMarkdown(saved)] : [saved];
		const outside = theirs.every((text) => isOutside(room, part, text, now));
		if (outside) replaceText(room.doc, part, format, saved);
	}, [room, ready, saved, part, format]);

	return {
		shared: sharedOf(live, part),
		wrote: (text) => {
			written.current = text;
		},
		saving: (text) => {
			if (room !== null) keepSave(room, part, text);
		},
		put: (text) => {
			if (room !== null) replaceText(room.doc, part, format, text);
		},
	};
}

// Replaces what `part` holds with `value`, as one change of the copy.
function replaceText(doc: Room["doc"], part: string, format: TextFormat, value: string) {
	if (format === "page") replacePage(doc, part, value);
	else replaceShared(doc, part, "line", value);
}
