import { describe, expect, it } from "vitest";

import type { RefFile } from "@/api";
import { fileName, lookOf, metaOf } from "@/components/content/refs/preview";

describe("lookOf", () => {
	it("shows images, videos, sounds, PDFs and text in the window, by type", () => {
		expect(lookOf("image/png", "a.png")).toBe("image");
		expect(lookOf("image/svg+xml", "a.svg")).toBe("image");
		expect(lookOf("video/quicktime", "a.mov")).toBe("video");
		expect(lookOf("audio/mpeg", "a.mp3")).toBe("audio");
		expect(lookOf("Application/PDF", "a.pdf")).toBe("pdf");
		expect(lookOf("text/calendar", "invite.ics")).toBe("text");
		expect(lookOf("application/ld+json", "a.jsonld")).toBe("text");
	});

	it("reads a file the library typed as nothing as text by its extension", () => {
		const unknown = "application/octet-stream";
		expect(lookOf(unknown, "fail_canary.app-1792572997826.log")).toBe("text");
		expect(lookOf(unknown, "build.YML")).toBe("text");
		expect(lookOf(unknown, ".env")).toBe(null);
		expect(lookOf("application/zip", "site.zip")).toBe(null);
		expect(lookOf("application/vnd.ms-powerpoint", "deck.ppt")).toBe(null);
	});
});

describe("metaOf", () => {
	it("says a file's size and its extension's type", () => {
		const file = (name: string, bytes: number): RefFile => ({
			name,
			kind: "file",
			mime: "application/octet-stream",
			bytes,
		});
		expect(metaOf(file("invite.ics", 512))).toBe("1 KB · ICS");
		expect(metaOf(file("Q3 deck.final.pdf", 2516582))).toBe("2.4 MB · PDF");
		expect(metaOf(file("README", 2048))).toBe("2 KB");
		expect(metaOf(file(".env", 2048))).toBe("2 KB");
	});
});

describe("fileName", () => {
	it("reads the last part of a path on any system", () => {
		expect(fileName("/Users/jane/Downloads/deck (1).pdf")).toBe("deck (1).pdf");
		expect(fileName("C:\\Users\\jane\\Downloads\\deck.pdf")).toBe("deck.pdf");
		expect(fileName("deck.pdf")).toBe("deck.pdf");
	});
});
