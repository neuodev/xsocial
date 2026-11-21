import type { AssetId, UploadId } from "@xsocial/common";
import type { Share } from "@xsocial/ui";
import { filter, take } from "remeda";

import type { UploadFailure } from "@/api";

/**
 * The rules behind an upload's row in Files: its words, its bar, and when files start. The store
 * moving files through these stages is hooks/optimistic/uploads.ts.
 *
 *   waiting → uploading → saving (the library storing it) → attaching (into the post); or failed
 */

const MB = 1024 * 1024;

/** The library's limit, 1 GB, as packages/core's `MAX_BYTES`; past 100 MB, the app sends it in parts. */
export const MAX_UPLOAD_BYTES = 1024 * MB;

/** How many files upload at once. */
const PARALLEL_UPLOADS = 2;

/** Why a row failed: the app's reasons (a cancel only removes it), or the post refusing the file. */
type RowFailure =
	| Exclude<UploadFailure, { reason: "cancelled" }>
	| { reason: "not-attached"; message: string };

export type Stage =
	| { kind: "waiting" }
	| { kind: "uploading"; sent: number }
	| { kind: "saving" }
	| { kind: "attaching" }
	| { kind: "failed"; failure: RowFailure };

export type UploadRow = {
	id: UploadId;
	/** Its saved draft's id, or its page's key before the draft is made. */
	owner: string;
	name: string;
	mime: string;
	bytes: number;
	stage: Stage;
	/** Its asset once in the library. */
	assetId: AssetId | null;
};

/** What a failed row says: in brief under its name, why, and whether Retry can help. */
type FailureWords = { short: string; why: string; retry: boolean };

/** What a row says under its name: its step; how far it is shows on its bar only. */
export function metaOf(row: UploadRow): string {
	const stage = row.stage;
	if (stage.kind === "waiting") return "Waiting to upload";
	if (stage.kind === "uploading") return "Uploading";
	if (stage.kind === "saving") return "Saving to your library";
	if (stage.kind === "attaching") return "Adding to the post";
	return failureWords(row, stage.failure).short;
}

/**
 * A row's bar: the share of its bytes sent (12 of 48 MB → 0.25); null (a sweep) while the library
 * or the post takes it; undefined for none.
 */
export function barOf(row: UploadRow): Share | undefined {
	const stage = row.stage;
	if (stage.kind === "uploading") return stage.sent / Math.max(row.bytes, 1);
	if (stage.kind === "saving" || stage.kind === "attaching") return null;
	return undefined;
}

export function failureWords(row: UploadRow, failure: RowFailure): FailureWords {
	switch (failure.reason) {
		case "too-large":
			return {
				short: "Too large",
				why: `It's ${Math.round(row.bytes / MB)} MB; the limit is 1 GB. Trim or compress it, then add it again.`,
				retry: false,
			};
		case "unreadable":
			return {
				short: "Can't be read",
				why: "Xsocial can't open it: it may have been moved or deleted. Add it again from where it is now.",
				retry: false,
			};
		case "unreachable":
			return {
				short: "Upload stopped",
				why: "Xsocial couldn't reach its server. Check your connection, then retry.",
				retry: true,
			};
		case "server-failed":
			return {
				short: "Didn't upload",
				why: "Xsocial's server had a problem storing it. Retry in a minute.",
				retry: true,
			};
		case "refused":
			return { short: "Not added", why: failure.message, retry: false };
		case "signed-out":
			return {
				short: "Not added",
				why: "You're signed out. Sign in again, then add it.",
				retry: false,
			};
		case "not-attached":
			return { short: "Not in the post yet", why: failure.message, retry: true };
	}
}

/** Whether a row's file is on its way. */
export function active(row: UploadRow): boolean {
	return row.stage.kind !== "failed";
}

/** Whether a row holds an upload slot. */
function busy(row: UploadRow): boolean {
	return row.stage.kind === "uploading" || row.stage.kind === "saving";
}

/** The waiting rows to start now, in order, as slots free: 1 busy, 3 waiting → the first. */
export function startable(rows: readonly UploadRow[]): UploadRow[] {
	const free = PARALLEL_UPLOADS - filter(rows, busy).length;
	if (free <= 0) return [];
	return take(
		filter(rows, (row) => row.stage.kind === "waiting"),
		free,
	);
}
