import type { LiveItem } from "@xsocial/common";
import { fillPage, pageMarkdown, replacePage, type Shared, useLatest } from "@xsocial/ui";
import { useEffect, useRef } from "react";

import { isOutside, keepSave, sharedOf, useLive } from "@/live/item";

// An item's page of text written live (item.ts): an idea's text, an issue's or a project's
// description, a ref's note, shared by the page editors (@xsocial/ui's `MarkdownEditor`) of
// everyone with the item open. The page tells it what is written (`wrote`) and what goes out to
// be saved (`saving`); it takes an outside edit of the item into the copy (Claude's) as `saved`,
// the item read again, comes with a text the room neither holds nor saved:
//
//   const page = useLivePage({ kind: "idea", id }, idea.body);
//   <MarkdownEditor shared={page.shared} onChange={(body) => { page.wrote(body); save(body); }} … />
//   save: page.saving(body), then api.updateIdea(…)
export type LivePage = {
	// Its part of the room's copy, for the editor; none until the room is known.
	shared: Shared | undefined;
	// What the editor holds now, as its `onChange` says it.
	wrote: (text: string) => void;
	// A text on its way to be saved: noted as the room's own before it goes.
	saving: (text: string) => void;
};

// The part of the item's copy that holds its page.
const PAGE = "page";

// The page of `item`, filled from `saved` (the item's text as last read) when this window keeps
// the room.
export function useLivePage(item: LiveItem, saved: string): LivePage {
	const latest = useLatest(saved);
	const live = useLive(item, (doc) => fillPage(doc, PAGE, latest.current));
	const room = live === null ? null : live.room;
	const ready = live?.ready === true;
	// What the editor holds now; null until it says.
	const written = useRef<string | null>(null);

	// The item read again, by the keeper: a text no window of the room holds or saved came from
	// outside, and replaces the copy's. Compared as a page writes it ("* a" is "- a"), so a text
	// saved as written elsewhere isn't taken for an edit.
	useEffect(() => {
		if (room === null || !ready || !room.keeps || written.current === null) return;
		const theirs = pageMarkdown(saved);
		if (isOutside(room, PAGE, theirs, written.current)) replacePage(room.doc, PAGE, saved);
	}, [room, ready, saved]);

	return {
		shared: sharedOf(live, PAGE),
		wrote: (text) => {
			written.current = text;
		},
		saving: (text) => {
			if (room !== null) keepSave(room, PAGE, text);
		},
	};
}
