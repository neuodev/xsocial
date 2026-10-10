import { createHash } from "node:crypto";
import { describe, expect, it } from "vitest";

import { CHANNELS, channelFor } from "@/channel";

// The extension ID Chrome gives a manifest `key`: the first 32 hex digits of the SHA-256 of the
// decoded key, each digit 0–f written as a letter a–p ("0e" → "ao").
function extensionId(key: string): string {
	const hex = createHash("sha256").update(Buffer.from(key, "base64")).digest("hex").slice(0, 32);
	return [...hex].map((digit) => String.fromCharCode(97 + Number.parseInt(digit, 16))).join("");
}

describe("channelFor", () => {
	it.each([
		["dev", CHANNELS.dev],
		["production", CHANNELS.prod],
		["test", CHANNELS.prod],
	])("%s → %o", (mode, expected) => {
		expect(channelFor(mode)).toBe(expected);
	});
});

describe("CHANNELS", () => {
	// The IDs the desktop app allows to start its native host (desktop/src-tauri/src/channel.rs).
	it("fixes each copy's extension ID with its key", () => {
		expect(extensionId(CHANNELS.prod.key)).toBe("eiacjjbonifgbhcgljdmgoigkidjgnmc");
		expect(extensionId(CHANNELS.dev.key)).toBe("ppeanbfnemnagaifoodbpaolgkpgmbcn");
	});

	// Two copies sharing any of these would clash in Chrome or overwrite each other's build.
	it.each(["name", "host", "key", "icons", "outDir"] as const)(
		"gives each copy its own %s",
		(field) => {
			expect(CHANNELS.prod[field]).not.toBe(CHANNELS.dev[field]);
		},
	);
});
