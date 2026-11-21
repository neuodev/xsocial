import path from "node:path";
import { defineConfig } from "vitest/config";

/**
 * Tests cover the panel's pure rules (src/**\/*.test.ts), such as where a card's act moves the
 * counts; the views themselves are checked where they render, in the extension's side panel.
 * `@/…` imports resolve to `src/`, as in tsconfig.json.
 */
export default defineConfig({
	resolve: {
		alias: { "@": path.join(import.meta.dirname, "src") },
	},
});
