import { flush, log } from "@/log";

// The dev extension reloads itself whenever `pnpm extension dev` (run by `pnpm desktop dev`)
// has rebuilt it, so a change shows in Chrome without pressing reload on its card. The watcher
// says "reload" over a WebSocket on localhost after each build (vite.config.ts, `reloader`);
// the service worker listens, and reloads the whole extension, panel included. An open
// WebSocket also keeps the service worker awake (Chrome 116+), so it never misses one.
//
// When the watcher is not running, the connection fails and is tried again every few seconds,
// quietly: the extension works as usual meanwhile. Only the dev copy listens (channel.ts,
// `reloadPort`).

// How long to wait before trying again, once the watcher is gone or not yet started.
const RETRY_AFTER = 3_000;

// The watcher's word for a finished build.
const RELOAD = "reload";

export function reloadOnRebuild(port: number): void {
	const socket = new WebSocket(`ws://127.0.0.1:${port}`);
	socket.addEventListener("open", () => log("info", "rebuilds-watched", { port }));
	socket.addEventListener("message", (event) => {
		if (event.data !== RELOAD) return;
		log("info", "extension-rebuilt");
		// The log's buffer first, which the reload would otherwise lose.
		void flush().then(() => chrome.runtime.reload());
	});
	socket.addEventListener("close", () => {
		setTimeout(() => reloadOnRebuild(port), RETRY_AFTER);
	});
}
