import path from "node:path";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// Builds the unpacked extension into dist/, the folder Chrome loads ("Load unpacked"): the side
// panel (panel.html and its assets), the service worker as dist/background.js, the name the
// manifest gives it, and public/ (the manifest and icons) copied as is.
//
// `pnpm extension dev` rebuilds on every change; then press reload on the extension's card in
// chrome://extensions (and reopen the panel).
export default defineConfig({
	plugins: [react(), tailwindcss()],
	resolve: {
		alias: {
			"@": path.join(import.meta.dirname, "src"),
			// The desktop window's design tokens and its import-free building blocks (styles.css,
			// logo.tsx, components/common/{button,notice,skeleton}.tsx), so the panel looks like
			// the app without a copy to drift. extension/turbo.json lists them as build inputs.
			"@desktop": path.join(import.meta.dirname, "../desktop/src"),
		},
	},
	build: {
		outDir: "dist",
		emptyOutDir: true,
		// Chrome loads the files as they are; there is no server to need small downloads, and
		// readable code is easier to debug in DevTools.
		minify: false,
		rolldownOptions: {
			input: {
				panel: path.join(import.meta.dirname, "panel.html"),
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
});
