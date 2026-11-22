/**
 * The timer every runtime this runs in has (browsers, the extension's worker, Workers). Declared
 * here, as common assumes no runtime's globals.
 */
declare function setTimeout(callback: () => void, ms: number): unknown;

/**
 * Waits `ms` milliseconds: resolves once they have passed.
 *
 *     await sleep(5_000); // 5 seconds later
 */
export function sleep(ms: number): Promise<void> {
	return new Promise((resolve) => setTimeout(resolve, ms));
}
