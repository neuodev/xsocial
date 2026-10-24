import { describe, expect, it } from "vitest";

import { carriesFiles } from "@/components/content/refs/drop";

describe("carriesFiles", () => {
	it("takes a drag of files, and leaves a link or a selection", () => {
		expect(carriesFiles(["Files"])).toBe(true);
		expect(carriesFiles(["text/uri-list", "text/plain"])).toBe(false);
		expect(carriesFiles([])).toBe(false);
	});
});
