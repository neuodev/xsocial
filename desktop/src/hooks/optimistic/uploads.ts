import { listen } from "@tauri-apps/api/event";
import { safe, type UploadId, UploadIdSchema } from "@xsocial/common";
import { useLatest } from "@xsocial/ui";
import { useMemo, useState, useSyncExternalStore } from "react";
import { filter, map } from "remeda";

import { type Asset, api, type Purpose, type Sent, SentSchema } from "@/api";
import { type Draft, savedIdOf } from "@/components/content/drafts/saving";
import {
	active,
	MAX_UPLOAD_BYTES,
	type Stage,
	startable,
	type UploadRow,
} from "@/components/content/drafts/uploading";
import { embedOf } from "@/components/content/library";
import { toast } from "@/toasts";

/**
 * The files on their way into drafts, one store for the window: each shows as a row at once,
 * uploads to the library two at a time, then goes into its draft and leaves the list. It outlives
 * its draft's page, so a file still lands in the post after the page is closed.
 */

/** What a draft adds to the library. */
const PURPOSE: Purpose = "content";

/** The app's progress event (src-tauri/src/commands/assets.rs). */
const UPLOAD_PROGRESS = "upload-progress";

/** Where a file's bytes come from: picked (read by the app by its token) or dropped. */
type Source = { kind: "chosen" } | { kind: "dropped"; file: File };

/** Puts a file the library took into its draft; rejects with why when the post refuses it. */
type Attach = (asset: Asset) => Promise<void>;

type Entry = { row: UploadRow; source: Source; attach: Attach; asset: Asset | null };

class Uploads {
	private entries: readonly Entry[] = [];
	/** The rows, a new array on each change, for `useSyncExternalStore`. */
	private shown: readonly UploadRow[] = [];
	private readonly listeners = new Set<() => void>();
	private listening = false;

	subscribe = (listener: () => void) => {
		this.listeners.add(listener);
		return () => {
			this.listeners.delete(listener);
		};
	};

	rows = () => this.shown;

	drop(owner: string, files: File[], attach: Attach) {
		this.add(
			files.map((file) =>
				entryOf(
					{
						id: UploadIdSchema.parse(crypto.randomUUID()),
						owner,
						name: file.name,
						mime: file.type,
						bytes: file.size,
					},
					{ kind: "dropped", file },
					attach,
				),
			),
		);
	}

	/** Opens the system's picker; the files chosen show as rows once it closes. */
	async choose(owner: string, media: boolean, attach: Attach) {
		const chosen = await safe(api.chooseUploads(media));
		const error = chosen.error();
		if (error) return toast(error.message);
		this.add(
			chosen.unwrap().map((file) =>
				entryOf(
					{
						id: file.token,
						owner,
						name: file.name,
						mime: file.mime,
						bytes: file.bytes,
					},
					{ kind: "chosen" },
					attach,
				),
			),
		);
	}

	/** Tries a failed file again: into the post if the library has it, else from the start. */
	retry(id: UploadId) {
		const entry = this.find(id);
		if (entry === undefined) return;
		if (entry.asset !== null) {
			this.attach(id, entry.asset);
			return;
		}
		this.stage(id, { kind: "waiting" });
		this.pump();
	}

	/**
	 * Takes a file off the list, stopping it on the app's side when there is something to stop:
	 * bytes going, or a picked file kept for a retry.
	 */
	remove(id: UploadId) {
		const entry = this.find(id);
		if (entry === undefined) return;
		this.forget(id);
		const going = entry.row.stage.kind === "uploading" || entry.row.stage.kind === "saving";
		if (going || entry.source.kind === "chosen") safe(api.cancelUpload(id));
		this.pump();
	}

	private add(added: Entry[]) {
		this.listen();
		this.entries = [...this.entries, ...added];
		this.changed();
		this.pump();
	}

	/** Starts waiting files as upload slots free. */
	private pump() {
		startable(map(this.entries, (entry) => entry.row)).forEach((row) => {
			this.run(row.id);
		});
	}

	private async run(id: UploadId) {
		const entry = this.find(id);
		if (entry === undefined) return;
		this.stage(id, { kind: "uploading", sent: 0 });
		const answered = await safe(upload(entry));
		// Removed meanwhile.
		if (this.find(id) === undefined) return this.pump();
		const error = answered.error();
		if (error) {
			this.stage(id, { kind: "failed", failure: { reason: "refused", message: error.message } });
			return this.pump();
		}
		const uploaded = answered.unwrap();
		if (uploaded.outcome === "failed") {
			const failure = uploaded.failure;
			if (failure.reason === "cancelled") this.forget(id);
			else this.stage(id, { kind: "failed", failure });
			return this.pump();
		}
		// The slot frees once the library has it; the next file starts as this one goes in.
		this.pump();
		await this.attach(id, uploaded.asset);
	}

	private async attach(id: UploadId, asset: Asset) {
		const entry = this.find(id);
		if (entry === undefined) return;
		this.update(id, (current) => ({
			...current,
			asset,
			row: { ...current.row, assetId: asset.id, stage: { kind: "attaching" } },
		}));
		const attached = await safe(entry.attach(asset));
		const error = attached.error();
		if (error) {
			this.stage(id, {
				kind: "failed",
				failure: { reason: "not-attached", message: error.message },
			});
			return;
		}
		this.forget(id);
	}

	private heard(progress: Sent) {
		if (this.find(progress.upload)?.row.stage.kind !== "uploading") return;
		const done = progress.sent >= progress.total;
		this.stage(
			progress.upload,
			done ? { kind: "saving" } : { kind: "uploading", sent: progress.sent },
		);
	}

	private listen() {
		if (this.listening) return;
		this.listening = true;
		listen(UPLOAD_PROGRESS, (event) => {
			const progress = SentSchema.safeParse(event.payload);
			if (progress.success) this.heard(progress.data);
		});
	}

	private find(id: UploadId): Entry | undefined {
		return this.entries.find((entry) => entry.row.id === id);
	}

	private stage(id: UploadId, stage: Stage) {
		this.update(id, (entry) => ({ ...entry, row: { ...entry.row, stage } }));
	}

	private update(id: UploadId, change: (entry: Entry) => Entry) {
		this.entries = map(this.entries, (entry) => (entry.row.id === id ? change(entry) : entry));
		this.changed();
	}

	private forget(id: UploadId) {
		this.entries = filter(this.entries, (entry) => entry.row.id !== id);
		this.changed();
	}

	private changed() {
		this.shown = map(this.entries, (entry) => entry.row);
		this.listeners.forEach((listener) => {
			listener();
		});
	}
}

function entryOf(
	file: Omit<UploadRow, "stage" | "assetId">,
	source: Source,
	attach: Attach,
): Entry {
	return {
		row: { ...file, stage: firstStage(file.bytes), assetId: null },
		source,
		attach,
		asset: null,
	};
}

/** Waiting, or failed at once when over 100 MB. */
function firstStage(bytes: number): Stage {
	if (bytes > MAX_UPLOAD_BYTES) return { kind: "failed", failure: { reason: "too-large" } };
	return { kind: "waiting" };
}

function upload(entry: Entry) {
	if (entry.source.kind === "chosen") {
		return api.addChosenFile({ token: entry.row.id, purpose: PURPOSE });
	}
	return api.uploadAssetBytes({ id: entry.row.id, file: entry.source.file, purpose: PURPOSE });
}

const uploads = new Uploads();

/**
 * A draft's files on their way, and whether any is still going (not failed), which holds its
 * sending. A file added to a saved draft is keyed by its id, so the draft opened again still shows
 * it; one added before the draft is made is this page's.
 */
export function useUploading(draft: Draft) {
	const [page] = useState(() => crypto.randomUUID());
	const saved = savedIdOf(draft.saved);
	const owner = saved ?? page;
	const latest = useLatest(draft);
	const all = useSyncExternalStore(uploads.subscribe, uploads.rows);
	const rows = useMemo(
		() => filter(all, (row) => row.owner === page || row.owner === saved),
		[all, page, saved],
	);
	const attach: Attach = (asset) => latest.current.addFiles([embedOf(asset)]);
	return {
		rows,
		going: rows.some(active),
		drop: (files: File[]) => uploads.drop(owner, files, attach),
		choose: (media: boolean) => uploads.choose(owner, media, attach),
		retry: (id: UploadId) => uploads.retry(id),
		remove: (id: UploadId) => uploads.remove(id),
	};
}

export type Uploading = ReturnType<typeof useUploading>;
