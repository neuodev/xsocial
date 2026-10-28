// Trying again what failed to load: the "Try again" under a failure line (unavailable.tsx) asks
// every load that failed, in the window or the panel, to load once more. Each loader (`useLoad`,
// `usePages`, the window's `useCommand`) listens while it is shown and, failed, shows loading
// again and reloads; one that loaded fine ignores it. Every failure, not the one line's alone: a
// screen whose list failed often has its counts or tags failed beside it, for the same reason
// (the server out of reach), and one press brings them all back.
//
//   Could not load the issues.
//          ↻ Try again          ← retryFailed(): each failed load reloads
const retriers = new Set<() => void>();

// Asks every load listening to try again, if it failed.
export function retryFailed() {
	for (const retry of [...retriers]) retry();
}

// Calls `retry` each time the user asks to try again, until what it returns stops it.
export function onRetry(retry: () => void): () => void {
	retriers.add(retry);
	return () => {
		retriers.delete(retry);
	};
}
