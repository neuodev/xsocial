// `run` one at a time, a burst of calls merged into one: called while it runs, it runs once more
// right after, however many times it was called meanwhile. What a screen's loads go through on
// each "changed": the app can say "changed" every second or two (the extension recording what it
// sees on LinkedIn, the agent working in a chat), faster than an answer comes back when the API is
// busy, and a load started for each would pile up until every request waited its turn, 20 seconds
// and more. Merged, a load never runs twice at once, and what it shows is still read after the
// last change.
//
//   const reload = coalesced(() => loadStatus());
//   reload();  ← runs
//   reload();  ← runs once the first is done…
//   reload();  ← …and this one with it: two runs in all, not three
//
// Each call resolves once a run started after it is done, so `await reload()` after a change of
// the screen's own always sees it. A run that fails rejects its callers, and the one after it
// runs all the same.
export function coalesced(run: () => Promise<void>): () => Promise<void> {
	// The run under way, and the one queued after it, which every call meanwhile shares; null
	// for none.
	let running: Promise<void> | null = null;
	let queued: Promise<void> | null = null;

	// Starts a run, forgetting it once it settles, so the next call starts afresh. It is forgotten
	// before the queued run starts: both wait on it, and the one attached first runs first.
	function start(): Promise<void> {
		const started = run();
		running = started;
		const forget = () => {
			if (running === started) running = null;
		};
		started.then(forget, forget);
		return started;
	}

	// The queued run, started once the one under way settles, whether it worked or not.
	function again(): Promise<void> {
		queued = null;
		return start();
	}

	return () => {
		if (running === null) return start();
		if (queued === null) queued = running.then(again, again);
		return queued;
	};
}
