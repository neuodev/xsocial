import { describe, expect, it } from "vitest";

import type { RefFile } from "@/api";
import { detailOf, fileName, lookOf } from "@/components/content/refs/preview";

describe("lookOf", () => {
	it("shows images, videos, PDFs and text in the window, and leaves the rest to download", () => {
		expect(lookOf("image/png")).toBe("image");
		expect(lookOf("image/svg+xml")).toBe("image");
		expect(lookOf("video/quicktime")).toBe("video");
		expect(lookOf("application/pdf")).toBe("pdf");
		expect(lookOf("text/csv")).toBe("text");
		expect(lookOf("text/markdown")).toBe("text");
		expect(lookOf("application/json")).toBe("text");
		expect(lookOf("application/ld+json")).toBe("text");
		expect(lookOf("Application/PDF")).toBe("pdf");
		expect(lookOf("application/vnd.ms-powerpoint")).toBe(null);
		expect(lookOf("application/zip")).toBe(null);
	});
});

describe("detailOf", () => {
	it("says a file's size and type", () => {
		const file: RefFile = {
			name: "deck.pdf",
			kind: "file",
			mime: "application/pdf",
			bytes: 2516582,
		};
		expect(detailOf(file)).toBe("2.4 MB · application/pdf");
	});
});

describe("fileName", () => {
	it("reads the last part of a path on any system", () => {
		expect(fileName("/Users/jane/Downloads/deck (1).pdf")).toBe("deck (1).pdf");
		expect(fileName("C:\\Users\\jane\\Downloads\\deck.pdf")).toBe("deck.pdf");
		expect(fileName("deck.pdf")).toBe("deck.pdf");
	});
});
