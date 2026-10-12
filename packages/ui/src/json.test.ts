import { describe, expect, it } from "vitest";

import { children } from "@/json";

describe("children", () => {
	it("lists an object's keys and an array's indexes", () => {
		expect(children({ a: 1, b: [2] })).toEqual([
			["a", 1],
			["b", [2]],
		]);
		expect(children(["x", "y"])).toEqual([
			["0", "x"],
			["1", "y"],
		]);
	});

	it("has none for a value that holds nothing", () => {
		expect(children("x")).toBeNull();
		expect(children(3)).toBeNull();
		expect(children(null)).toBeNull();
	});
});
