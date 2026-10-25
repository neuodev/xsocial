import { describe, expect, it } from "vitest";

import { fileReference, filesTaken, sendingFiles, sentFileOf } from "@/agent/files";
import { markerOf } from "@/agent/reference";

const file = (name: string) => ({ name, mediaType: "application/pdf", data: "JVBERi0xLjQ=" });

describe("files sent with a message", () => {
	it("names each by its place, in the order the text names them", () => {
		const a = markerOf(fileReference("x", "a.pdf"));
		const b = markerOf(fileReference("y", "b.md"));
		const sending = sendingFiles(`${b} vs ${a}, and ${b}`, [
			{ id: "x", sent: file("a.pdf") },
			{ id: "y", sent: file("b.md") },
		]);

		expect(sending.text).toBe("@[b.md](file:0) vs @[a.pdf](file:1), and @[b.md](file:0)");
		expect(sending.files.map((sent) => sent.name)).toEqual(["b.md", "a.pdf"]);
	});

	it("leaves out a file whose chip was taken out, and keeps a chip of no file as written", () => {
		const sending = sendingFiles("See @[old.pdf](file:9)", [{ id: "x", sent: file("a.pdf") }]);

		expect(sending).toEqual({ text: "See @[old.pdf](file:9)", files: [] });
	});

	it("takes ten files at most, each 10 MB at most", () => {
		const of = (name: string, size: number) => new File([new Uint8Array(size)], name);

		expect(filesTaken([of("a.pdf", 10)], 0).taken.length).toBe(1);
		expect(filesTaken([of("big.pdf", 10 * 1024 * 1024 + 1)], 0).refused).toEqual([
			"big.pdf is over 10 MB: only smaller files go with a message.",
		]);
		expect(filesTaken([of("c.pdf", 10)], 10)).toEqual({
			taken: [],
			refused: ["A message carries at most 10 files; the rest were left out."],
		});
	});

	it("finds the file a sent message's chip names, by its place", () => {
		const files = ["deck", "notes"];
		expect(sentFileOf(fileReference("1", "notes.md"), files)).toBe("notes");
		expect(sentFileOf(fileReference("7", "gone.md"), files)).toBeNull();
		expect(sentFileOf(fileReference("7f3a", "box.md"), files)).toBeNull();
		expect(sentFileOf({ kind: "idea", id: "0", title: "Why" }, files)).toBeNull();
	});
});
