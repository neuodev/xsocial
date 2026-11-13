import { RepositoryIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { ChangedFile } from "@/api";
import { isPicture, sideName, sidesOf, sourceOf, whereOn } from "@/components/pulls/svg";

function file(status: string): ChangedFile {
	return { path: "a.svg", status, additions: 1, deletions: 0, patch: null, previous: null };
}

describe("isPicture", () => {
	it("draws an SVG, whatever its case, and nothing else", () => {
		expect(isPicture("web/logo.svg")).toBe(true);
		expect(isPicture("icons/A.SVG")).toBe(true);
		expect(isPicture("web/logo.png")).toBe(false);
		expect(isPicture("svg/readme.md")).toBe(false);
	});
});

describe("sidesOf", () => {
	it("draws an added file after, a removed one before, any other both", () => {
		expect(sidesOf(file("added"))).toEqual(["head"]);
		expect(sidesOf(file("removed"))).toEqual(["base"]);
		expect(sidesOf(file("modified"))).toEqual(["base", "head"]);
		expect(sidesOf(file("renamed"))).toEqual(["base", "head"]);
	});
});

describe("whereOn", () => {
	const commits = {
		repositoryId: RepositoryIdSchema.parse("r1"),
		head: "9f3c1d2",
		base: "1d5fe91",
	};

	it("reads each side at its commit, a renamed file's base at its path before", () => {
		const renamed = { ...file("renamed"), path: "b/a.svg", previous: "a.svg" };

		expect(whereOn(file("modified"), "base", commits)).toEqual({
			repositoryId: "r1",
			path: "a.svg",
			commit: "1d5fe91",
		});
		expect(whereOn(renamed, "head", commits)?.path).toBe("b/a.svg");
		expect(whereOn(renamed, "base", commits)?.path).toBe("a.svg");
	});

	it("reads no base of an added file, nor head of a removed one", () => {
		expect(whereOn(file("added"), "base", commits)).toBe(null);
		expect(whereOn(file("added"), "head", commits)?.commit).toBe("9f3c1d2");
		expect(whereOn(file("removed"), "head", commits)).toBe(null);
	});
});

describe("sourceOf", () => {
	it("makes the text an image's data URL, escaped", () => {
		expect(sourceOf("<svg/>")).toBe("data:image/svg+xml;charset=utf-8,%3Csvg%2F%3E");
	});
});

describe("sideName", () => {
	it("names each side", () => {
		expect(sideName("base")).toBe("Before");
		expect(sideName("head")).toBe("After");
	});
});
