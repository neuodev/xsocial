import { describe, expect, it } from "vitest";
import { z } from "zod";

import { draftSchema, historySchema } from "@/app/strategy";

// The strategy itself stands in as a text: the helpers wrap whatever schema they are given.
const Text = z.string();

describe("historySchema", () => {
	it("reads a page of versions, the latest first, one never saved without its version", () => {
		const page = {
			versions: [
				{
					strategy: "second",
					version: { id: "v2", number: 2, savedBy: "jane", savedAt: 2 },
				},
				{ strategy: "first", version: null },
			],
			next: "v0",
		};
		expect(historySchema(Text).parse(page)).toEqual(page);
	});

	it("refuses a version with a field it does not know", () => {
		const page = {
			versions: [{ strategy: "s", version: null, extra: 1 }],
			next: null,
		};
		expect(historySchema(Text).safeParse(page).success).toBe(false);
	});
});

describe("draftSchema", () => {
	it("reads a draft and the version it was started from", () => {
		const draft = { strategy: "editing", basedOn: "v2", updatedBy: "jane", updatedAt: 3 };
		expect(draftSchema(Text).parse(draft)).toEqual(draft);
	});
});
