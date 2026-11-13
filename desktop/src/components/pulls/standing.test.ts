import { RepositoryIdSchema } from "@xsocial/common";
import { ago } from "@xsocial/ui";
import { describe, expect, it } from "vitest";

import type { Diff } from "@/api";
import { pendingDiff, standingOf, stopQuestion, underWay } from "@/components/pulls/standing";

const NOW = 1_800_000_000_000;
const MINUTE = 60_000;

// A diff of acme/app#118 at 9f3c1d2, jane's, started 6 minutes ago, as `change` says.
function diff(change: Partial<Diff>): Diff {
	const started = pendingDiff({
		repositoryId: RepositoryIdSchema.parse("r1"),
		number: 118,
		headSha: "9f3c1d2",
		me: "jane",
		now: NOW - 6 * MINUTE,
	});
	return { ...started, id: "d1", ...change };
}

const names: Record<string, string> = { jane: "jane", omar: "omar" };
const nameOf = (id: string) => names[id] ?? id;

function lineOf(latest: Diff | null, me = "omar") {
	return standingOf({ diff: latest, headSha: "9f3c1d2", now: NOW, me, nameOf }).line;
}

describe("standingOf", () => {
	it("says it isn't prepared for review before any diff", () => {
		expect(lineOf(null)).toBe("Not prepared for review yet.");
		expect(lineOf(diff({ status: "superseded", supersededBy: "d2" }))).toBe(
			"Not prepared for review yet.",
		);
	});

	it("says whose desktop a waiting diff waits for, since it started", () => {
		expect(lineOf(diff({}))).toBe(`Waiting for jane's desktop · ${ago(NOW - 6 * MINUTE, NOW)}`);
		expect(lineOf(diff({}), "jane")).toBe(
			`Waiting for your desktop · ${ago(NOW - 6 * MINUTE, NOW)}`,
		);
	});

	it("says who prepares it on which desktop while its lease holds", () => {
		const building = diff({
			status: "building",
			leasedOn: "Jane's MacBook",
			heardAt: NOW - MINUTE,
			leaseUntil: NOW + MINUTE,
		});

		expect(lineOf(building)).toBe(
			`jane is preparing it on Jane's MacBook · ${ago(NOW - 6 * MINUTE, NOW)}`,
		);
		expect(lineOf(building, "jane")).toMatch(/^You're preparing it on Jane's MacBook/);
	});

	it("waits again once its desktop went quiet, since it was last heard from", () => {
		const quiet = diff({
			status: "building",
			leasedOn: "Jane's MacBook",
			heardAt: NOW - 3 * MINUTE,
			leaseUntil: NOW - MINUTE,
		});

		expect(lineOf(quiet)).toBe(`Waiting for jane's desktop · ${ago(NOW - 3 * MINUTE, NOW)}`);
	});

	it("says when it was prepared, or why it couldn't be", () => {
		const built = diff({ status: "built", groups: [], updatedAt: NOW - 120 * MINUTE });

		expect(lineOf(built)).toBe(`Prepared by jane's desktop · ${ago(NOW - 120 * MINUTE, NOW)}`);
		expect(lineOf(diff({ status: "failed", error: "Claude timed out" }))).toBe(
			"Couldn't prepare it: Claude timed out",
		);
	});

	it("is outdated once the pull request has commits the diff didn't read", () => {
		const standing = (headSha: string) =>
			standingOf({ diff: diff({ status: "built" }), headSha, now: NOW, me: null, nameOf });

		expect(standing("9f3c1d2").outdated).toBe(false);
		expect(standing("aa11bb2").outdated).toBe(true);
		expect(
			standingOf({ diff: null, headSha: "aa11bb2", now: NOW, me: null, nameOf }).outdated,
		).toBe(false);
	});
});

describe("starting over", () => {
	it("asks first only while a diff is under way", () => {
		expect(underWay(null)).toBe(false);
		expect(underWay(diff({}))).toBe(true);
		expect(underWay(diff({ status: "building" }))).toBe(true);
		expect(underWay(diff({ status: "built" }))).toBe(false);
		expect(underWay(diff({ status: "failed" }))).toBe(false);
	});

	it("names whose build it stops", () => {
		expect(stopQuestion(diff({}), "omar", nameOf)).toBe("Stop jane's and start over?");
		expect(stopQuestion(diff({}), "jane", nameOf)).toBe("Stop yours and start over?");
	});
});
