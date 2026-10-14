import "fake-indexeddb/auto";

import { afterEach, describe, expect, it, vi } from "vitest";

import {
	clearLogs,
	countLogs,
	type Entry,
	flush,
	LEVELS,
	log,
	readLogs,
	toJsonLines,
	trimLogs,
} from "@/log";

afterEach(async () => {
	await clearLogs();
	vi.restoreAllMocks();
});

// Quiet: each entry also goes to the console.
function silence() {
	for (const level of LEVELS) vi.spyOn(console, level).mockImplementation(() => undefined);
}

describe("log", () => {
	it("keeps entries in IndexedDB once flushed, oldest first", async () => {
		silence();
		log("info", "tab-recording", { tabId: 42 });
		log("warn", "record-failed", { message: "The app closed" });
		expect(await countLogs()).toBe(0);

		await flush();

		const entries = await readLogs();
		expect(entries.map((entry) => [entry.level, entry.event, entry.context])).toEqual([
			["info", "tab-recording", { tabId: 42 }],
			["warn", "record-failed", { message: "The app closed" }],
		]);
	});

	it("drops the entries older than kept, then the oldest beyond the most kept", async () => {
		silence();
		vi.spyOn(Date, "now").mockReturnValue(1_000);
		log("info", "old");
		await flush();
		vi.spyOn(Date, "now").mockReturnValue(10_000);
		for (const event of ["a", "b", "c"]) log("info", event);
		await flush();

		await trimLogs({ now: 10_000, keepFor: 5_000, keepAtMost: 2 });

		expect((await readLogs()).map((entry) => entry.event)).toEqual(["b", "c"]);
	});
});

describe("toJsonLines", () => {
	it("writes one JSON entry per line", () => {
		const entries: Entry[] = [
			{ at: 1, level: "info", event: "worker-started", context: {} },
			{ at: 2, level: "debug", event: "request-captured", context: { status: 200 } },
		];

		expect(toJsonLines(entries)).toBe(
			'{"at":1,"level":"info","event":"worker-started","context":{}}\n' +
				'{"at":2,"level":"debug","event":"request-captured","context":{"status":200}}\n',
		);
		expect(toJsonLines([])).toBe("");
	});
});
