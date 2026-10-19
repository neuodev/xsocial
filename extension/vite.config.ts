import { readFileSync } from "node:fs";
import path from "node:path";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig, type Plugin } from "vite";
import { WebSocketServer } from "ws";

import { type Channel, channelFor } from "./src/channel";
import { completed, SharedManifestSchema } from "./src/manifest";

// Builds one copy of the unpacked extension, the folder Chrome loads ("Load unpacked"): the
// side panel (panel.html and its assets), the offscreen document the service worker reads pages
// in (offscreen.html, src/offscreen.ts), the service worker as background.js, the name the
// manifest gives it, and the channel's manifest.json and icons.
//
//   vite build             → dist/      the prod copy, the one the installed app ships
//   vite build --mode dev  → dist-dev/  the dev copy, the one `pnpm desktop dev` ships
//
// `pnpm extension build` makes both; `pnpm extension dev` rebuilds the dev copy on every
// change; then press reload on its card in chrome://extensions (and reopen the panel).
export default defineConfig(({ mode }) => {
	const channel = channelFor(mode);
	return {
		plugins: [react(), tailwindcss(), packaged(channel), reloader(channel)],
		resolve: {
			alias: { "@": path.join(import.meta.dirname, "src") },
		},
		build: {
			outDir: channel.outDir,
			emptyOutDir: true,
			// Chrome loads the files as they are; there is no server to need small downloads, and
			// readable code is easier to debug in DevTools.
			minify: false,
			rolldownOptions: {
				input: {
					panel: path.join(import.meta.dirname, "panel.html"),
					offscreen: path.join(import.meta.dirname, "offscreen.html"),
					background: path.join(import.meta.dirname, "src/background.ts"),
				},
				output: {
					entryFileNames: (chunk) => {
						if (chunk.name === "background") return "background.js";
						return "assets/[name]-[hash].js";
					},
				},
			},
		},
	};
});

// Tells the dev extension in Chrome to reload itself after each rebuild (src/reload.ts): while
// `pnpm extension dev` watches (`vite build --watch --mode dev`, which `pnpm desktop dev` runs
// too), a WebSocket server on localhost at the channel's `reloadPort` says "reload" to every
// connected extension once the new files are written. Nothing for a one-off `vite build`, nor
// for the prod copy, which has no port.
function reloader(channel: Channel): Plugin {
	let server: WebSocketServer | null = null;
	return {
		name: "xsocial-reloader",
		configResolved(config) {
			if (config.build.watch === null || channel.reloadPort === null || server !== null) return;
			server = new WebSocketServer({ host: "127.0.0.1", port: channel.reloadPort });
		},
		writeBundle() {
			for (const client of server?.clients ?? []) client.send("reload");
		},
	};
}

// The icon sizes Chrome asks for, each a PNG in extension/icons/<channel>/.
const ICON_SIZES = [16, 32, 48, 128];

// Writes the channel's manifest.json (manifest.json completed by src/manifest.ts) and copies its
// icons to icons/<size>.png, the paths the manifest names. Watched, so `pnpm extension dev`
// rebuilds when manifest.json changes.
function packaged(channel: Channel): Plugin {
	const file = (name: string) => path.join(import.meta.dirname, name);
	return {
		name: "xsocial-packaged",
		buildStart() {
			this.addWatchFile(file("manifest.json"));
		},
		generateBundle() {
			const shared = SharedManifestSchema.parse(
				JSON.parse(readFileSync(file("manifest.json"), "utf8")),
			);
			this.emitFile({
				type: "asset",
				fileName: "manifest.json",
				source: `${JSON.stringify(completed(shared, channel), null, "\t")}\n`,
			});
			for (const size of ICON_SIZES) {
				this.emitFile({
					type: "asset",
					fileName: `icons/${size}.png`,
					source: readFileSync(file(`icons/${channel.icons}/${size}.png`)),
				});
			}
		},
	};
}
