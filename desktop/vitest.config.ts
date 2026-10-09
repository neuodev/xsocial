import path from "node:path";
import { defineConfig } from "vitest/config";

// Tests cover the window's own logic (src/**/*.test.ts); components need the native side and
// are checked by running the app.
export default defineConfig({
	resolve: {
		alias: { "@": path.join(import.meta.dirname, "src") },
	},
});
