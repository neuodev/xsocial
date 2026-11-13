import type { RepositoryId } from "@xsocial/common";
import { ago } from "@xsocial/ui";

import type { Diff } from "@/api";

// Where a pull request's latest diff stands, as its page says it above the files (docs/pulls.md,
// §6.3): who orders its files and on which desktop, whom it waits for, why it failed, or that
// the pull request moved on since. Pure: the clock and the names are passed in.

// What the page needs to say it: the latest diff (null before any), the PR's head now, the
// time, the member asking, and each member's name by their id.
export type Asked = {
	diff: Diff | null;
	headSha: string;
	now: number;
	me: string | null;
	nameOf: (id: string) => string;
};

// The line, and whether the diff is outdated (the PR has commits it didn't read).
export type Standing = { line: string; outdated: boolean };

// The line for the latest diff, from its status and its lease.
//
// | diff                                  | line                                                     |
// | ------------------------------------- | -------------------------------------------------------- |
// | none                                  | "Not prepared for review yet."                           |
// | waiting, jane's, started 6 min ago    | "Waiting for jane's desktop · 6 min. ago"                |
// | building on "Jane's MacBook", held    | "jane is preparing it on Jane's MacBook · 1 min. ago"    |
// | building, its lease run out           | "Waiting for jane's desktop · 3 min. ago" (last heard)   |
// | built, 2 hours ago                    | "Prepared by jane's desktop · 2 hr. ago"                 |
// | failed "Claude timed out"             | "Couldn't prepare it: Claude timed out"                  |
// | the asker's own                       | "Waiting for your desktop", "You're preparing it…"       |
export function standingOf(asked: Asked): Standing {
	return { line: lineOf(asked), outdated: outdatedOf(asked) };
}

function lineOf({ diff, now, me, nameOf }: Asked): string {
	if (diff === null || diff.status === "superseded") return "Not prepared for review yet.";
	const mine = diff.startedBy === me;
	const whose = mine ? "your" : `${nameOf(diff.startedBy)}'s`;
	if (diff.status === "failed") return failedLine(diff.error);
	if (diff.status === "built") return `Prepared by ${whose} desktop · ${ago(diff.updatedAt, now)}`;
	if (diff.status === "building" && held(diff, now)) {
		const who = mine ? "You're" : `${nameOf(diff.startedBy)} is`;
		return `${who} preparing it${onDevice(diff.leasedOn)} · ${ago(diff.createdAt, now)}`;
	}
	// Waiting since it started, or building under a lease run out since it was last heard from.
	const since = diff.heardAt === null ? diff.createdAt : diff.heardAt;
	return `Waiting for ${whose} desktop · ${ago(since, now)}`;
}

// Why it couldn't be prepared: "Couldn't prepare it: Claude timed out".
function failedLine(error: string | null): string {
	if (error === null) return "Couldn't prepare it.";
	return `Couldn't prepare it: ${error}`;
}

// The device building it, as the line ends: " on Jane's MacBook"; nothing when unnamed.
function onDevice(device: string | null): string {
	if (device === null) return "";
	return ` on ${device}`;
}

// Whether a desktop holds the diff's lease at `now`: until its lease runs out.
function held(diff: Diff, now: number): boolean {
	return diff.leaseUntil !== null && diff.leaseUntil > now;
}

// Whether the diff read an older head than the PR's now: its order may miss files since.
function outdatedOf({ diff, headSha }: Asked): boolean {
	if (diff === null || diff.status === "superseded") return false;
	return diff.headSha !== headSha;
}

// Whether a diff is under way, so starting over stops someone's build: the page asks first.
export function underWay(diff: Diff | null): boolean {
	return diff !== null && (diff.status === "waiting" || diff.status === "building");
}

// The question asked before starting over a diff under way: "Stop jane's and start over?", or
// "Stop yours and start over?" for the asker's own.
export function stopQuestion(
	diff: Diff,
	me: string | null,
	nameOf: (id: string) => string,
): string {
	const whose = diff.startedBy === me ? "yours" : `${nameOf(diff.startedBy)}'s`;
	return `Stop ${whose} and start over?`;
}

// The diff shown the moment the member starts one, before the app answers (AGENTS.md, React):
// waiting for their own desktop, at the PR's head now, its layers and groups not known yet.
export function pendingDiff(pending: {
	repositoryId: RepositoryId;
	number: number;
	headSha: string;
	me: string;
	now: number;
}): Diff {
	return {
		id: "pending",
		repositoryId: pending.repositoryId,
		number: pending.number,
		headSha: pending.headSha,
		baseSha: "",
		status: "waiting",
		startedBy: pending.me,
		leasedOn: null,
		heardAt: null,
		leaseUntil: null,
		attempts: 0,
		layers: [],
		groups: null,
		files: 0,
		truncated: false,
		error: null,
		supersededBy: null,
		createdAt: pending.now,
		updatedAt: pending.now,
	};
}
