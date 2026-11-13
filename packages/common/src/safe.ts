/**
 * Failures as values, instead of `try`/`catch`: one function, `safe`, whatever it is given, which
 * says by its type what comes back.
 *
 *   safe(() => JSON.parse(text))  → Result, at once
 *   safe(save(row))               → SafePromise: awaited, a Result
 *   safe(() => save(row))         → SafePromise, also catching a throw before the promise exists
 *   safe(() => save(row), policy) → SafePromise, trying again as the policy says
 *
 * Give it the promise when nothing in `save(row)` can throw before the promise exists, as the
 * argument is worked out before `safe` is entered. Give it a function otherwise, or for several
 * statements.
 */

/** How a Result turned out: the value, or the error. */
type Outcome<T> = { ok: true; value: T } | { ok: false; error: Error };

/** Exported as a type only: results come from `safe`, never `new`. */
export type { Result };

/** What came of something that may have failed. */
class Result<T> {
	private constructor(private readonly outcome: Outcome<T>) {}

	/** A success with this value. */
	static ok<T>(value: T): Result<T> {
		return new Result<T>({ ok: true, value });
	}

	/** A failure with this error. */
	static err<T>(error: Error): Result<T> {
		return new Result<T>({ ok: false, error });
	}

	/**
	 * The value, or it throws the error, as Rust's unwrap, or expect when given a message, which
	 * wraps the error as its cause.
	 *
	 *   ok(1).unwrap()              → 1
	 *   err(boom).unwrap()          → throws boom
	 *   err(boom).unwrap("saving")  → throws Error("saving"), its cause boom
	 */
	unwrap(message?: string): T {
		if (this.outcome.ok) return this.outcome.value;
		if (message === undefined) throw this.outcome.error;
		throw new Error(message, { cause: this.outcome.error });
	}

	/** The error; undefined on a success. */
	error(): Error | undefined {
		if (this.outcome.ok) return undefined;
		return this.outcome.error;
	}

	/** Whether it failed: a type predicate, so error() is then an Error. */
	errored(): this is Errored<T> {
		return !this.outcome.ok;
	}

	/** Whether it succeeded: a type predicate, so error() is then undefined. */
	succeeded(): this is Succeeded<T> {
		return this.outcome.ok;
	}
}

/** A Result known to have failed. */
interface Errored<T> extends Result<T> {
	error(): Error;
}

/** A Result known to have succeeded. */
interface Succeeded<T> extends Result<T> {
	error(): undefined;
}

/** Awaited, a Result, as it never rejects; or unwrapped in one step with `await safe(p).unwrap()`. */
export type SafePromise<T> = Promise<Result<T>> & {
	/** The value, or a rejection with the error, as Result's unwrap. */
	unwrap(message?: string): Promise<T>;
};

/**
 * What `safe` gives for a function returning `R`:
 *
 *   number           → Result<number>
 *   Promise<number>  → SafePromise<number>
 *   any              → Result<any>, as `any` says nothing of a promise (JSON.parse)
 *   never            → Result<never>, as a function that only throws returns no promise
 *   unknown          → Result<unknown> | SafePromise<unknown>, as it may be either: await it
 *   T, a generic     → either as well, as T may be a promise, so `await safe(async () => call())`;
 *                      where that must stay synchronous, a zod schema's `safeParse` needs no `safe`
 */
type SafeOf<R> = 0 extends 1 & R
	? Result<R>
	: [R] extends [never]
		? Result<never>
		: unknown extends R
			? Result<R> | SafePromise<R>
			: R extends PromiseLike<infer T>
				? SafePromise<T>
				: Result<R>;

/**
 * Anything can be thrown; wrapping non-Errors keeps error().message safe to read, and the original
 * value stays reachable as the cause.
 */
function toError(thrown: unknown): Error {
	if (thrown instanceof Error) return thrown;
	return new Error(String(thrown), { cause: thrown });
}

/** Whether `value` is a promise, or anything else that awaits like one. */
function isThenable(value: unknown): value is PromiseLike<unknown> {
	return (
		value !== null &&
		(typeof value === "object" || typeof value === "function") &&
		"then" in value &&
		typeof value.then === "function"
	);
}

/**
 * The promise as a SafePromise. Attached rather than subclassing Promise, whose then() would
 * construct the subclass, and made on call, so a result nobody unwraps never becomes an unhandled
 * rejection.
 */
function settle<T>(promise: PromiseLike<T>): SafePromise<T> {
	const settled = (async () => {
		try {
			return Result.ok(await promise);
		} catch (error) {
			return Result.err<T>(toError(error));
		}
	})();
	return Object.assign(settled, {
		unwrap: (message?: string) => settled.then((result) => result.unwrap(message)),
	});
}

/**
 * A failed Result that also awaits like a promise. A function that throws before returning has not
 * said whether it would have returned a promise, so this answers both callers: one reading the
 * Result, and one awaiting it or calling `.then`, who gets a plain Result. Its `unwrap` throws at
 * once, which in `await safe(fn).unwrap()` is the same as a rejection.
 */
function failNow(error: Error): Result<never> {
	const settled = Promise.resolve(Result.err<never>(error));
	return Object.assign(Result.err<never>(error), {
		// biome-ignore lint/suspicious/noThenProperty: awaiting this is the point, as said above.
		then: settled.then.bind(settled),
		catch: settled.catch.bind(settled),
		finally: settled.finally.bind(settled),
	});
}

/**
 * How to try again: how many attempts in all, and how long to wait after each failure, the first
 * wait growing by the coefficient each time, up to the maximum:
 *
 *   { attempts: 3, initial: 500, coefficient: 2, maximum: 5_000 }
 *     → waits 500 ms after the 1st failure, 1 s after the 2nd; the 3rd is the last
 *   { attempts: 5, initial: 2_000, coefficient: 1, maximum: 2_000 }
 *     → waits 2 s after each of the first four failures
 */
export type RetryPolicy = {
	/** Attempts in all, the first included: 1 never tries again. */
	attempts: number;
	/** The wait after the first failure, in milliseconds: 500. */
	initial: number;
	/** What each wait is multiplied by for the next: 2 doubles it, 1 keeps it. */
	coefficient: number;
	/** The longest a wait grows to, in milliseconds: 5_000. */
	maximum: number;
};

/** Settles a promise: a SafePromise, which never rejects. */
export function safe<T>(promise: PromiseLike<T>): SafePromise<T>;
/** Runs a function: a Result, or a SafePromise when it returns a promise (SafeOf). */
export function safe<R>(fn: () => R): SafeOf<R>;
/**
 * Runs a function, and again after a wait each time it fails, as `policy` says. Its Result is the
 * first success, or the last failure. Only a function can be tried again, as a promise has already
 * started:
 *
 *   3 attempts: fails, fails, succeeds → its value, after waits of 500 and 1,000 ms
 *   3 attempts: fails three times      → the third failure, after the same two waits
 *   1 attempt: fails                   → that failure, at once
 */
export function safe<T>(fn: () => PromiseLike<T>, policy: RetryPolicy): SafePromise<T>;
export function safe(input: PromiseLike<unknown> | (() => unknown), policy?: RetryPolicy): unknown {
	/** A promise has already started, so it can only be settled; what is left is a function. */
	if (isThenable(input)) return settle(input);
	if (policy !== undefined) return retry(input, policy);

	/** Run here, so a throw before any promise exists is caught too. */
	try {
		const value = input();
		if (isThenable(value)) return settle(value);
		return Result.ok(value);
	} catch (error) {
		return failNow(toError(error));
	}
}

/** Runs `fn` until it succeeds or the attempts run out, as `safe` says with a policy. */
function retry(fn: () => unknown, policy: RetryPolicy): SafePromise<unknown> {
	return settle(
		(async () => {
			for (let attempt = 1; ; attempt += 1) {
				const result = await safe(fn);
				if (result.succeeded() || attempt >= policy.attempts) return result.unwrap();
				await sleep(retryInterval({ policy, attempt }));
			}
		})(),
	);
}

/**
 * How long to wait after the attempt that failed, in milliseconds: the initial wait, times the
 * coefficient once for each failure before, held at the maximum:
 *
 *   initial 500, coefficient 2, maximum 5,000: after the 1st → 500 × 2⁰ = 500; the 3rd → 500 × 2²
 *   = 2,000; the 5th → 500 × 2⁴ = 8,000, held at 5,000
 */
export function retryInterval({
	policy,
	attempt,
}: {
	/** How to try again. */
	policy: RetryPolicy;
	/** The attempt that failed, from 1. */
	attempt: number;
}): number {
	const grown = policy.initial * policy.coefficient ** (attempt - 1);
	return Math.min(grown, policy.maximum);
}

/**
 * The timer every runtime this runs in has (browsers, the extension's worker, Workers). Declared
 * here, as common assumes no runtime's globals.
 */
declare function setTimeout(callback: () => void, ms: number): unknown;

/** Resolves once `ms` milliseconds have passed. */
function sleep(ms: number): Promise<void> {
	return new Promise((resolve) => setTimeout(resolve, ms));
}
