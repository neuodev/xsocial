import path from "node:path";
import { defineConfig } from "vitest/config";

// Tests cover the components' pure rules (src/**/*.test.ts), such as an avatar's initials;
// the components themselves are checked where they render, in the desktop window and the
// extension's panel.
export default defineConfig({
	resolve: {
		alias: { "@": path.join(import.meta.dirname, "src") },
	},
});
