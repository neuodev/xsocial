import path from "node:path";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// Set by `tauri dev` when the app runs on a device other than this machine (iOS, Android),
// which must reach the dev server over the network instead of localhost.
const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
	plugins: [react(), tailwindcss()],
	resolve: {
		alias: { "@": path.join(import.meta.dirname, "src") },
	},
	// Keep Rust compiler errors from `tauri dev` on screen.
	clearScreen: false,
	server: {
		// tauri.conf.json's devUrl points at this port, so fail rather than pick another.
		port: 1420,
		strictPort: true,
		host: host ?? false,
		hmr: hmr(host),
		// Cargo rebuilds src-tauri itself; Vite reloading on its changes would be noise.
		watch: { ignored: ["**/src-tauri/**"] },
	},
});

function hmr(host: string | undefined) {
	if (!host) return undefined;
	return { protocol: "ws", host, port: 1421 };
}
