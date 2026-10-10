import path from "node:path";
import { defineConfig } from "vitest/config";

// Tests cover the extension's pure rules (src/**/*.test.ts); the panel and the service worker
// need Chrome and are checked by loading the extension.
export default defineConfig({
	resolve: {
		alias: { "@": path.join(import.meta.dirname, "src") },
	},
});
