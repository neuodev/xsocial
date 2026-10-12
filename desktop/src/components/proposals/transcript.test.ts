import { describe, expect, it } from "vitest";

import type { Attempt } from "@/api";
import { facts } from "@/components/proposals/transcript";

function attempt(end: Attempt["end"], model: string | null = "claude-opus-5-5"): Attempt {
	return { outcome: "accepted", reason: null, model, steps: [], end, messages: [] };
}

describe("facts", () => {
	it("says the model, turns, duration and cost of an attempt that ended", () => {
		const ended = attempt({
			answer: null,
			error: null,
			costUsd: 0.0412,
			durationMs: 31_000,
			turns: 5,
		});

		expect(facts(ended)).toEqual(["claude-opus-5-5", "5 turns", "31 s", "$0.04"]);
	});

	it("says one turn, and leaves out what is unknown", () => {
		const quick = attempt({
			answer: null,
			error: null,
			costUsd: null,
			durationMs: 900,
			turns: 1,
		});

		expect(facts(quick)).toEqual(["claude-opus-5-5", "1 turn", "1 s"]);
	});

	it("says nothing of an attempt that never started", () => {
		expect(facts(attempt(null, null))).toEqual([]);
	});
});
