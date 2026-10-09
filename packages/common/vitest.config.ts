import path from "node:path";
import { defineConfig } from "vitest/config";

export default defineConfig({
	resolve: {
		alias: { "@": path.join(import.meta.dirname, "src") },
	},
	test: {
		coverage: {
			provider: "v8",
			include: ["src/**/*.ts"],
			// Shared by every workspace, so every line is tested; the run fails below 100%.
			thresholds: { 100: true },
		},
	},
});
