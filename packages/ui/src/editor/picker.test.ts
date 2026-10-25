import { describe, expect, it } from "vitest";

import { extensionOf } from "@/editor/picker";

describe("extensionOf", () => {
	it("says what a file is by its name's end", () => {
		expect(extensionOf("deck.pdf")).toBe("pdf");
		expect(extensionOf("q3.plan.xlsx")).toBe("xlsx");
	});

	it("says file for a name with no extension", () => {
		expect(extensionOf("README")).toBe("file");
		expect(extensionOf(".env")).toBe("file");
		expect(extensionOf("notes.")).toBe("file");
	});
});
