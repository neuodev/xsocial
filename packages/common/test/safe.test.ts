import { describe, expect, it } from "vitest";

import { safe, safeAsync, safePromise } from "@/safe";

describe("safe", () => {
	it("returns the value of a function that succeeds", () => {
		const result = safe(() => 42);

		expect(result.succeeded()).toBe(true);
		expect(result.errored()).toBe(false);
		expect(result.error()).toBeUndefined();
		expect(result.unwrap()).toBe(42);
	});

	it("captures what a failing function throws", () => {
		const result = safe(() => {
			throw new Error("boom");
		});

		expect(result.errored()).toBe(true);
		expect(result.succeeded()).toBe(false);
		expect(result.error()?.message).toBe("boom");
		expect(() => result.unwrap()).toThrow("boom");
	});

	it("wraps the error in a message when unwrapping with one", () => {
		const result = safe(() => {
			throw new Error("boom");
		});

		expect(() => result.unwrap("could not do it")).toThrow("could not do it");
	});

	it("turns a thrown non-Error into an Error, keeping it as the cause", () => {
		const result = safe(() => {
			throw "a string";
		});

		expect(result.error()?.message).toBe("a string");
		expect(result.error()?.cause).toBe("a string");
	});
});

describe("safeAsync", () => {
	it("resolves to the value of a promise that succeeds", async () => {
		expect((await safeAsync(async () => "done")).unwrap()).toBe("done");
		await expect(safeAsync(async () => "done").unwrap()).resolves.toBe("done");
	});

	it("captures a rejection, and a throw before the promise exists", async () => {
		const rejected = await safeAsync(async () => {
			throw new Error("later");
		});
		const thrown = await safeAsync(() => {
			throw new Error("now");
		});

		expect(rejected.error()?.message).toBe("later");
		expect(thrown.error()?.message).toBe("now");
	});

	it("rejects when unwrapped in one step with a message", async () => {
		await expect(
			safeAsync(async () => {
				throw new Error("boom");
			}).unwrap("could not do it"),
		).rejects.toThrow("could not do it");
	});
});

describe("safePromise", () => {
	it("settles an existing promise", async () => {
		expect((await safePromise(Promise.resolve(1))).unwrap()).toBe(1);
		expect((await safePromise(Promise.reject(new Error("no")))).errored()).toBe(true);
	});
});
