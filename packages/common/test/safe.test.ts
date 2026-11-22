import { afterEach, describe, expect, it, vi } from "vitest";

import { computeRetryInterval, safe } from "@/safe";

afterEach(() => vi.useRealTimers());

describe("safe, given a function", () => {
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

	it("resolves to the value of an async function that succeeds", async () => {
		expect((await safe(async () => "done")).unwrap()).toBe("done");
		await expect(safe(async () => "done").unwrap()).resolves.toBe("done");
	});

	it("captures a rejection, and a throw before any promise exists, awaited alike", async () => {
		const rejected = await safe(async () => {
			throw new Error("later");
		});
		const thrown = await safe((): Promise<string> => {
			throw new Error("now");
		});

		expect(rejected.error()?.message).toBe("later");
		expect(thrown.error()?.message).toBe("now");
	});

	it("rejects when unwrapped in one step with a message", async () => {
		await expect(
			safe(async () => {
				throw new Error("boom");
			}).unwrap("could not do it"),
		).rejects.toThrow("could not do it");
	});
});

describe("safe, given a promise", () => {
	it("settles it: its value, or its rejection as an error", async () => {
		expect((await safe(Promise.resolve(1))).unwrap()).toBe(1);
		expect((await safe(Promise.reject(new Error("no")))).errored()).toBe(true);
	});
});

describe("safe, given a retry policy", () => {
	const policy = { attempts: 3, initial: 500, coefficient: 2, maximum: 5_000 };

	it("tries again after each failure, until one succeeds", async () => {
		vi.useFakeTimers();
		const fn = vi
			.fn<() => Promise<string>>()
			.mockRejectedValueOnce(new Error("1st"))
			.mockRejectedValueOnce(new Error("2nd"))
			.mockResolvedValue("3rd");

		const result = safe(fn, policy);
		await vi.advanceTimersByTimeAsync(500 + 1_000);

		expect((await result).unwrap()).toBe("3rd");
		expect(fn).toHaveBeenCalledTimes(3);
	});

	it("gives the last failure once the attempts run out", async () => {
		vi.useFakeTimers();
		const fn = vi.fn<() => Promise<string>>().mockRejectedValue(new Error("down"));

		const result = safe(fn, policy);
		await vi.advanceTimersByTimeAsync(500 + 1_000);

		expect((await result).error()?.message).toBe("down");
		expect(fn).toHaveBeenCalledTimes(3);
	});
});

describe("computeRetryInterval", () => {
	const policy = { attempts: 9, initial: 500, coefficient: 2, maximum: 5_000 };

	it("grows by the coefficient after each failure, held at the maximum", () => {
		expect(computeRetryInterval({ policy, attempt: 1 })).toBe(500);
		expect(computeRetryInterval({ policy, attempt: 3 })).toBe(2_000);
		expect(computeRetryInterval({ policy, attempt: 5 })).toBe(5_000);
	});
});
