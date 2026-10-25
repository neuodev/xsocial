import { describe, expect, it } from "vitest";

import { movedFrom, openOf } from "@/components/feed/queue";

describe("openOf", () => {
	it("keeps the one asked for while it is in the list", () => {
		expect(openOf(["a", "b", "c"], "b", 1)).toBe("b");
	});

	it("opens the one that came after it once it leaves, held at the end", () => {
		expect(openOf(["a", "c"], "b", 1)).toBe("c");
		expect(openOf(["a"], "b", 1)).toBe("a");
		expect(openOf([], "b", 1)).toBeNull();
	});

	it("opens the first when none was asked for", () => {
		expect(openOf(["a", "b", "c"], null, 0)).toBe("a");
	});
});

describe("movedFrom", () => {
	it("moves a step, held at the list's ends", () => {
		const ids = ["a", "b", "c"];
		expect(movedFrom(ids, "a", 1)).toBe("b");
		expect(movedFrom(ids, "c", 1)).toBe("c");
		expect(movedFrom(ids, "a", -1)).toBe("a");
		expect(movedFrom(ids, null, 1)).toBe("a");
	});
});
