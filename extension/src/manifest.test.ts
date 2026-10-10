import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { CHANNELS } from "@/channel";
import { completed, SharedManifestSchema } from "@/manifest";

const shared = SharedManifestSchema.parse(
	JSON.parse(readFileSync(path.join(import.meta.dirname, "../manifest.json"), "utf8")),
);

describe("manifest.json", () => {
	// Parsing it above already proves manifest.json fits the schema; these are what it refuses.
	it.each([
		["a name", { ...shared, name: "Xsocial" }],
		["a key", { ...shared, key: "MIIB…" }],
		["a toolbar title", { ...shared, action: { ...shared.action, default_title: "Xsocial" } }],
	])("refuses %s, which belongs to a channel", (_, manifest) => {
		expect(SharedManifestSchema.safeParse(manifest).success).toBe(false);
	});
});

describe("completed", () => {
	it("names the dev copy and fixes its ID, keeping everything shared", () => {
		const manifest = completed(shared, CHANNELS.dev);
		expect(manifest).toMatchObject({
			name: "Xsocial Dev",
			key: CHANNELS.dev.key,
			version: shared.version,
			action: { default_title: "Xsocial Dev", default_icon: shared.action.default_icon },
			permissions: shared.permissions,
		});
	});

	it("names the prod copy Xsocial", () => {
		const manifest = completed(shared, CHANNELS.prod);
		expect(manifest.name).toBe("Xsocial");
		expect(manifest.key).toBe(CHANNELS.prod.key);
		expect(manifest.action.default_title).toBe("Xsocial");
	});
});
