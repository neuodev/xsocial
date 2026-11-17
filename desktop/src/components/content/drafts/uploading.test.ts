import { UploadIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import {
	barOf,
	failureWords,
	metaOf,
	type Stage,
	startable,
	type UploadRow,
} from "@/components/content/drafts/uploading";

const MB = 1024 * 1024;

/** A row of a 48 MB video, at `stage`. */
function row(stage: Stage, bytes = 48 * MB, id = "u1"): UploadRow {
	return {
		id: UploadIdSchema.parse(id),
		owner: "w1",
		name: "launch.mp4",
		mime: "video/mp4",
		bytes,
		stage,
		assetId: null,
	};
}

const uploading = (sent: number): Stage => ({ kind: "uploading", sent });

describe("metaOf", () => {
	it("says the step a file is at, never how far it is", () => {
		expect(metaOf(row({ kind: "waiting" }))).toBe("Waiting to upload");
		expect(metaOf(row(uploading(21 * MB)))).toBe("Uploading");
		expect(metaOf(row({ kind: "saving" }))).toBe("Saving to your library");
		expect(metaOf(row({ kind: "attaching" }))).toBe("Adding to the post");
		expect(metaOf(row({ kind: "failed", failure: { reason: "unreachable" } }))).toBe(
			"Upload stopped",
		);
	});
});

describe("barOf", () => {
	it("fills as bytes go, sweeps while unmeasured, and is gone otherwise", () => {
		expect(barOf(row(uploading(12 * MB)))).toBe(0.25);
		expect(barOf(row({ kind: "saving" }))).toBeNull();
		expect(barOf(row({ kind: "waiting" }))).toBeUndefined();
	});
});

describe("failureWords", () => {
	it("says why, and offers Retry only where it can help", () => {
		const big = row({ kind: "waiting" }, 140 * MB);
		expect(failureWords(big, { reason: "too-large" })).toEqual({
			short: "Too large",
			why: "It's 140 MB; the limit is 100 MB. Trim or compress it, then add it again.",
			retry: false,
		});
		expect(failureWords(big, { reason: "server-failed" }).retry).toBe(true);
		expect(failureWords(big, { reason: "refused", message: "No." })).toEqual({
			short: "Not added",
			why: "No.",
			retry: false,
		});
		expect(failureWords(big, { reason: "not-attached", message: "Publora is down." }).retry).toBe(
			true,
		);
	});
});

describe("startable", () => {
	it("starts waiting files as slots free, two at most at once", () => {
		const rows = [
			row(uploading(1), MB, "a"),
			row({ kind: "waiting" }, MB, "b"),
			row({ kind: "waiting" }, MB, "c"),
		];
		expect(startable(rows).map((each) => each.id)).toEqual(["b"]);
		expect(startable([row(uploading(1), MB, "a"), row({ kind: "saving" }, MB, "d")])).toEqual([]);
	});
});
