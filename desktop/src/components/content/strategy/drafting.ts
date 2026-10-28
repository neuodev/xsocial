import { safeAsync } from "@xsocial/common";
import { useEffect, useRef, useState } from "react";

import type { z } from "zod";

import { changed } from "@/components/content/strategy/form";
import { useSharedStrategy } from "@/components/content/strategy/live";
import { useAutosave } from "@/hooks/autosave";
import type { Live } from "@/live/item";

// A strategy as it is edited (docs/strategy.md, §9): every change shown at once and saved as its
// draft after the pause (`useAutosave`), until Publish keeps it as the next version, or Discard
// goes back to the one published. The saves, the publish and the discard take turns in one
// queue, so a draft saved late never lands after what was published:
//
//   typed "Payroll"   → 600 ms → save_strategy_draft { … "Payroll" … }
//   Publish           → save_strategy (checked, a new version; the API drops the draft)
//   a save still due  → dropped: what it would have kept is published already
export type Drafting<T> = {
	// The strategy as it shows in the form.
	edited: T;
	// A change from the form: shown at once, saved as the draft after the pause.
	edit: (next: T) => void;
	// Whether a draft is being saved now, for the bar's spinner.
	saving: boolean;
	// Whether what is edited differs from what is published, so Publish and Discard show.
	dirty: boolean;
	// Publishes what is edited, as the next version; rejects with why it was refused.
	publish: () => Promise<void>;
	// Goes back to what is published, dropping the draft.
	discard: () => Promise<void>;
};

// Written live (`live`, the strategy's room; live.ts), the form shows the room's copy, written
// into as it changes, every member's edits merging; with no room (one reading, or the room not
// caught up yet) it is its own, as above.
export function useDrafting<T extends object>({
	published,
	draft,
	saveDraft,
	discardDraft,
	publish,
	live,
	schema,
}: {
	published: T;
	// The draft to start from; null to start from what is published.
	draft: T | null;
	saveDraft: (strategy: T) => Promise<unknown>;
	discardDraft: () => Promise<unknown>;
	publish: (strategy: T) => Promise<unknown>;
	// The strategy's room, to write it live; null for none.
	live: Live | null;
	// How a strategy reads, for the room's copy to be read back.
	schema: z.ZodType<T>;
}): Drafting<T> {
	const [edited, setEdited] = useState<T>(() => draft ?? published);
	const [busy, setBusy] = useState(0);
	// What is edited, as the queue's tasks read it when their turn comes.
	const current = useRef(edited);
	const queue = useRef<Promise<unknown>>(Promise.resolve());
	// Counts publishes and discards: a save queued before one of them is dropped after it.
	const round = useRef(0);
	// Whether an edit made here waits to be saved, so a draft read meanwhile is older than it.
	const unsaved = useRef(false);
	// The draft last read, as JSON, to tell a new one from the same one read again.
	const read = useRef(JSON.stringify(draft ?? published));
	// The room's copy, once caught up: what shows, as anyone changes it.
	const shared = useSharedStrategy(live, schema, (strategy) => {
		current.current = strategy;
		setEdited(strategy);
	});

	// A draft changed elsewhere (the agent's set_org_strategy_item as the user watches, another
	// admin, a Discard in another window), read again as the app says something changed, shows
	// in the form: taken in once nothing edited here waits to be saved, so the user's typing wins
	// and their own save, read back, changes nothing.
	//
	//   the agent sets the category   → the form shows it
	//   the user typed a moment ago   → theirs stays, saved over it in a moment
	//
	// Written live, the copy holds what shows: the room's keeper takes such a draft into it, as
	// what changed from the room's last save, so every member's edits since stay (live.ts).
	useEffect(() => {
		const incoming = draft ?? published;
		const text = JSON.stringify(incoming);
		if (text === read.current) return;
		read.current = text;
		if (shared !== null) return shared.outside(incoming);
		if (unsaved.current || text === JSON.stringify(current.current)) return;
		current.current = incoming;
		setEdited(incoming);
	}, [draft, published, shared]);

	// Runs `task` in its turn, the spinner on while it does; its failure rejects what it returns,
	// for the caller's toast, and the queue goes on.
	function run(task: () => Promise<unknown>): Promise<void> {
		const next = queue.current.then(async () => {
			setBusy((count) => count + 1);
			const done = await safeAsync(task);
			setBusy((count) => count - 1);
			if (done.errored()) throw done.error();
		});
		queue.current = next.catch(() => undefined);
		return next;
	}

	// A draft saved, unless a publish or a discard came after its change. Written live, what is
	// saved is the copy as it is then (every member's edits merged in), noted as the room's own.
	const save = useAutosave(
		({ strategy: edited, at }: { strategy: T; at: number }) =>
			run(async () => {
				if (at !== round.current) return;
				const strategy = shared === null ? edited : current.current;
				shared?.saving(strategy);
				await saveDraft(strategy);
				// Saved, and nothing edited since: a draft read from now on is as new as it.
				if (strategy === current.current) unsaved.current = false;
			}),
		"strategy",
	);

	// A change from the form, written into the room's copy too, for everyone, when live.
	function edit(next: T) {
		shared?.write(current.current, next);
		current.current = next;
		unsaved.current = true;
		setEdited(next);
		save({ strategy: next, at: round.current });
	}

	return {
		edited,
		edit,
		saving: busy > 0,
		dirty: changed(published, edited),
		publish: () =>
			run(async () => {
				await publish(current.current);
				round.current += 1;
				unsaved.current = false;
			}),
		// Back to what is published, for everyone when live.
		discard: () => {
			round.current += 1;
			unsaved.current = false;
			shared?.write(current.current, published);
			current.current = published;
			setEdited(published);
			return run(discardDraft);
		},
	};
}

// The draft to start the form from: the one saved, when it was started from the version
// published now; none otherwise, so a draft just published (whose drop the window has not read
// yet) is not taken for new edits.
//
// | draft's basedOn | published version | starts from |
// | --------------- | ----------------- | ----------- |
// | v3              | v3                | the draft   |
// | none            | none              | the draft   |
// | v3              | v4                | v4          |
export function startOf<T>(
	draft: { strategy: T; basedOn: string | null } | null,
	version: { id: string } | null,
): T | null {
	if (draft === null) return null;
	const published = version === null ? null : version.id;
	if (draft.basedOn !== published) return null;
	return draft.strategy;
}
