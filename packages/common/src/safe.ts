// Exported as a type only: results come from the safe* functions, never `new`.
export type { Result };

class Result<T> {
	// Exactly one of the two is set; `failure` being undefined is what marks success.
	private constructor(
		private readonly value: T | undefined,
		private readonly failure: Error | undefined,
	) {}

	static ok<T>(value: T): Result<T> {
		return new Result<T>(value, undefined);
	}

	static err<T>(error: Error): Result<T> {
		return new Result<T>(undefined, error);
	}

	// Rust's unwrap, or expect when given a message; the message wraps the error as its cause.
	unwrap(message?: string): T {
		if (this.failure === undefined) return this.value as T;
		throw message === undefined ? this.failure : new Error(message, { cause: this.failure });
	}

	error(): Error | undefined {
		return this.failure;
	}

	// Type predicates, so that after the check error() is typed Error or undefined, not both.
	errored(): this is Errored<T> {
		return this.failure !== undefined;
	}

	succeeded(): this is Succeeded<T> {
		return this.failure === undefined;
	}
}

interface Errored<T> extends Result<T> {
	error(): Error;
}

interface Succeeded<T> extends Result<T> {
	error(): undefined;
}

export function safe<T>(fn: () => T): Result<T> {
	try {
		return Result.ok(fn());
	} catch (error) {
		return Result.err(toError(error));
	}
}

// Awaited, a Result; or unwrapped in one step with `await safePromise(p).unwrap()`.
export type SafePromise<T> = Promise<Result<T>> & { unwrap(message?: string): Promise<T> };

export function safeAsync<T>(fn: () => Promise<T>): SafePromise<T> {
	// Awaiting inside the try also catches a callback that throws before returning its promise.
	const result = (async () => {
		try {
			return Result.ok(await fn());
		} catch (error) {
			return Result.err<T>(toError(error));
		}
	})();
	// Attached rather than subclassing Promise, whose then() would construct the subclass.
	// Created on call, so a result nobody unwraps never becomes an unhandled rejection.
	return Object.assign(result, {
		unwrap: (message?: string) => result.then((settled) => settled.unwrap(message)),
	});
}

export function safePromise<T>(promise: Promise<T>): SafePromise<T> {
	return safeAsync(() => promise);
}

// Anything can be thrown; wrapping non-Errors keeps error().message safe to read, and the
// original value stays reachable as the cause.
function toError(thrown: unknown): Error {
	return thrown instanceof Error ? thrown : new Error(String(thrown), { cause: thrown });
}
