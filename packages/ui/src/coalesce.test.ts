import { describe, expect, it } from "vitest";

import { coalesced } from "@/coalesce";

// A run to drive by hand: each call starts one, which `finish` (or `fail`) settles, oldest first.
function controlled() {
	const pending: { resolve: () => void; reject: (error: Error) => void }[] = [];
	let started = 0;
	const run = () => {
		started += 1;
		return new Promise<void>((resolve, reject) => pending.push({ resolve, reject }));
	};
	// Lets every promise callback queued so far run, as an `await` in the app would.
	const settle = () => new Promise((resolve) => setTimeout(resolve, 0));
	return {
		run,
		started: () => started,
		finish: async () => {
			pending.shift()?.resolve();
			await settle();
		},
		fail: async () => {
			pending.shift()?.reject(new Error("offline"));
			await settle();
		},
	};
}

describe("coalesced", () => {
	it("runs at once when nothing runs", () => {
		const loads = controlled();
		coalesced(loads.run)();
		expect(loads.started()).toBe(1);
	});

	it("merges the calls made while it runs into one run after it", async () => {
		const loads = controlled();
		const reload = coalesced(loads.run);
		reload();
		reload();
		reload();
		reload();
		expect(loads.started()).toBe(1);
		await loads.finish();
		expect(loads.started()).toBe(2);
		await loads.finish();
		expect(loads.started()).toBe(2);
	});

	it("resolves a call made while it runs only once the run after it is done", async () => {
		const loads = controlled();
		const reload = coalesced(loads.run);
		reload();
		let seen = false;
		reload().then(() => {
			seen = true;
		});
		await loads.finish();
		expect(seen).toBe(false);
		await loads.finish();
		expect(seen).toBe(true);
	});

	it("runs afresh once all is done", async () => {
		const loads = controlled();
		const reload = coalesced(loads.run);
		reload();
		await loads.finish();
		reload();
		expect(loads.started()).toBe(2);
	});

	it("still runs the queued run after one that failed", async () => {
		const loads = controlled();
		const reload = coalesced(loads.run);
		reload().catch(() => {});
		reload();
		await loads.fail();
		expect(loads.started()).toBe(2);
	});
});
