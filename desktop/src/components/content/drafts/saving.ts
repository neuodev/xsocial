import { type AssetId, AssetIdSchema, safe } from "@xsocial/common";
import { type Embed, useLatest } from "@xsocial/ui";
import { useRef, useState } from "react";

import { api, type Publication, type PublicationChange, toastFailure } from "@/api";
import {
	changeOf,
	newOf,
	type Seed,
	takenIn,
	type Written,
	writtenOf,
} from "@/components/content/drafts/draft";
import { useAutosave } from "@/hooks/autosave";

// A draft as the composer writes it (composer.tsx): what is saved in Publora (`saved`, null until
// it is made), what is written (`written`, saved a moment after each pause and as the composer
// closes), the library's files waiting to go in until it is made (`waiting`, by id), and whether
// a save is on its way.
//
// Every save goes through one queue, in turn, so the draft is made once however fast it is
// written, and a file added while it is being made goes in after:
//
//   "Hi" on LinkedIn written    → draft_publication, the draft made (saved: p1)
//   team.png added meanwhile    → waits for it, then add_publication_medium on p1
//   "Hi!" written               → update_publication on p1: { content: "Hi!" }
//
// Before there is some text and a channel nothing is made: files added wait (`waiting`), and go
// in with the draft when it is made. Sending it (`send`: scheduled, out now, back to a draft)
// waits its turn too, after what is written is saved. A failure is a toast; the queue goes on.
//
// What Publora has of it now, read again whenever something changed (the agent's
// update_publication as the user watches), is taken in by `takeIn` once nothing is on its way,
// when nothing written here waits to be saved (`takenIn`): the user's typing wins.
//
// Written live with the draft's other editors (live.ts), the text is the room's, merged: before
// each change to it goes to Publora, `onSaving` is told it (for the room to know its own saves
// from an outside edit), and Publora's newer post is noted as saved (`note`) rather than taken
// in, the room deciding what shows.
export function useDraft({
	start,
	seed,
	onSaving,
}: {
	start: Publication | null;
	seed: Seed;
	onSaving?: (change: PublicationChange) => void;
}) {
	const [saved, setSaved] = useState(start);
	const [written, setWritten] = useState(() => writtenOf(start, seed));
	const [waiting, setWaiting] = useState(seed.assetIds);
	// Its tags until it is made, which go in with it; a saved draft's are its own.
	const [tagIds, setTagIds] = useState(seed.tagIds);
	const [busy, setBusy] = useState(0);

	// The same, as the queue's tasks read them when their turn comes, not when they were queued.
	const current = useRef({
		saved: start,
		written: writtenOf(start, seed),
		waiting: seed.assetIds,
		tagIds: seed.tagIds,
	});
	// The tasks queued, each starting once the last one is done; a draft deleted takes no more.
	const queue = useRef<Promise<unknown>>(Promise.resolve());
	const gone = useRef(false);
	// Told of each change before it goes, as passed last: the queue's tasks run later.
	const saving = useLatest(onSaving);

	function keep(publication: Publication) {
		current.current.saved = publication;
		setSaved(publication);
	}

	function wait(assetIds: AssetId[]) {
		current.current.waiting = assetIds;
		setWaiting(assetIds);
	}

	// Runs `task` in its turn, keeping the draft it answers (null for none); its failure rejects
	// what it returns, for the caller's toast, and the queue goes on to the next.
	function run(task: () => Promise<Publication | null>): Promise<void> {
		const next = queue.current.then(async () => {
			if (gone.current) return;
			setBusy((count) => count + 1);
			const done = await safe(task);
			setBusy((count) => count - 1);
			if (done.errored()) throw done.error();
			const answer = done.unwrap();
			if (answer !== null) keep(answer);
		});
		queue.current = next.catch(() => undefined);
		return next;
	}

	// Saves what is written: makes the draft once it has text and a channel, the files waiting
	// in it; changes it after, only in what differs.
	async function persist(text: Written): Promise<Publication | null> {
		const now = current.current.saved;
		if (now !== null) {
			const change = changeOf(now, text);
			if (change === null) return null;
			saving.current?.(change);
			return api.updatePublication({ id: now.id, change });
		}
		const draft = newOf(text, { ...seed, tagIds: current.current.tagIds }, current.current.waiting);
		if (draft === null) return null;
		const made = await api.draftPublication(draft);
		wait([]);
		return made;
	}

	const save = useAutosave((text: Written) => run(() => persist(text)), "draft");

	// Publora's newer post (`latest`) taken in, in the queue's turn so no save of ours is under
	// way (and without showing as one), only for this draft once made; what is written here,
	// unsaved, keeps it out.
	function takeIn(latest: Publication) {
		queue.current = queue.current.then(() => {
			const now = current.current.saved;
			if (gone.current || now === null || now.id !== latest.id) return;
			const theirs = takenIn(now, current.current.written, latest);
			if (theirs === null) return;
			keep(latest);
			current.current.written = theirs;
			setWritten(theirs);
		});
	}

	// Publora's newer post (`latest`) noted as what is saved, in the queue's turn, what is
	// written left as it is: for a draft written live, whose room decides what shows (live.ts).
	// Each save then changes only what differs from what Publora has.
	function note(latest: Publication) {
		queue.current = queue.current.then(() => {
			const now = current.current.saved;
			if (gone.current || now === null || now.id !== latest.id) return;
			keep(latest);
		});
	}

	// A change to what is written: shown at once, saved after the pause.
	function write(change: Partial<Written>) {
		const next = { ...current.current.written, ...change };
		current.current.written = next;
		setWritten(next);
		save(next);
	}

	/**
	 * Puts library files into the draft, or keeps them waiting before it is made. Rejects with
	 * Publora's words, for the caller to show.
	 */
	function addFiles(embeds: Embed[]): Promise<void> {
		return run(async () => {
			const now = current.current.saved;
			// The files' ids as the library's picker (packages/ui's `Embed`) gives them, plain
			// strings, branded where they enter the draft: "a1" → the AssetId "a1".
			const ids = embeds.map((embed) => AssetIdSchema.parse(embed.id));
			if (now === null) {
				const before = current.current.waiting;
				wait([...before, ...ids.filter((id) => !before.includes(id))]);
				return null;
			}
			let added: Publication | null = null;
			for (const assetId of ids) {
				added = await api.addPublicationMedium({ id: now.id, assetId });
			}
			return added;
		});
	}

	// A file taken off: out of the draft, by its medium's id; or out of those waiting, by its
	// library id.
	function removeMedium(mediaId: string) {
		const now = current.current.saved;
		if (now === null) return;
		toastFailure(run(() => api.removePublicationMedium({ id: now.id, mediaId })));
	}

	function removeWaiting(assetId: AssetId) {
		toastFailure(
			run(async () => {
				wait(current.current.waiting.filter((id) => id !== assetId));
				return null;
			}),
		);
	}

	// All its tags from now on, in its turn: kept to go in with it, before it is made; its own,
	// after (TagMenu raises the toast).
	function tag(ids: string[]) {
		return run(async () => {
			const now = current.current.saved;
			if (now !== null) return api.updatePublication({ id: now.id, change: { tagIds: ids } });
			current.current.tagIds = ids;
			setTagIds(ids);
			return null;
		});
	}

	// Deletes it in Publora once what is queued is done, and saves nothing more of it; whether it
	// went.
	async function remove(): Promise<boolean> {
		const now = current.current.saved;
		if (now === null) return true;
		await queue.current;
		const deleted = await toastFailure(api.deletePublication(now.id));
		if (deleted) gone.current = true;
		return deleted;
	}

	// Sends it as `sending` says: scheduled at a moment, out now, or back to a draft. What is
	// written goes first, in its turn, so what goes out is what the page shows, not what was
	// saved before the last pause. Whether it went (a refusal is a toast: a time passed, a limit
	// broken).
	function send(sending: Sending): Promise<boolean> {
		return toastFailure(
			run(async () => {
				const made = await persist(current.current.written);
				if (made !== null) keep(made);
				const now = current.current.saved;
				if (now === null) throw new Error("Write something and pick a channel first.");
				return sent(now.id, sending);
			}),
		);
	}

	return {
		saved,
		written,
		waiting,
		tagIds,
		saving: busy > 0,
		write,
		addFiles,
		removeMedium,
		removeWaiting,
		tag,
		remove,
		send,
		takeIn,
		note,
	};
}

export type Draft = ReturnType<typeof useDraft>;

/** A saved draft's id; null before it is made. */
export function savedIdOf(saved: Publication | null): string | null {
	if (saved === null) return null;
	return saved.id;
}

// How a draft is sent: scheduled at a moment (milliseconds), out now, or back to a draft.
export type Sending = { at: number } | "now" | "draft";

// Sends the publication `id` as `sending` says; the publication, as the app answers it.
function sent(id: string, sending: Sending): Promise<Publication> {
	if (sending === "now") return api.publishNow(id);
	if (sending === "draft") return api.unschedulePublication(id);
	return api.schedulePublication({ id, at: sending.at });
}
