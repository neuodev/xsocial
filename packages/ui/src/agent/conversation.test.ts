import { describe, expect, it } from "vitest";

import { takenOf } from "@/agent/conversation";

// A file of `name` and `type`, as the system hands it.
function file(name: string, type: string): File {
	return new File(["x"], name, { type });
}

describe("takenOf", () => {
	it("takes the images that fit, in order, and says why each other is left out", () => {
		const some = takenOf([file("a.png", "image/png"), file("b.pdf", "application/pdf")], 10);
		expect(some.taken.map((each) => each.name)).toEqual(["a.png"]);
		expect(some.refused).toEqual(["b.pdf isn't an image: only images go with a message."]);

		const many = takenOf(
			[file("a.png", "image/png"), file("c.png", "image/png"), file("d.png", "image/png")],
			2,
		);
		expect(many.taken.map((each) => each.name)).toEqual(["a.png", "c.png"]);
		expect(many.refused).toEqual(["A message carries at most 10 images; the rest were left out."]);
		expect(takenOf([file("a.png", "image/png")], 0).taken).toEqual([]);
	});
});
