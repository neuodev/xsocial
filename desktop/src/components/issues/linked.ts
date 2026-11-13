import type { RepositoryId } from "@xsocial/common";

import type { Pull, PullLinks } from "@/api";
import type { Loaded } from "@/hooks/command";

// An issue's pull requests as its "PRs" field shows them (pulls.tsx), and what linking or
// unlinking one does to them before the app answers: pure, so the optimistic change (AGENTS.md,
// React) is tested apart from the screen.

// A link as the field shows it: which pull request, and the pull request as GitHub has it now
// (null when it can't be seen), as the app answers it, or as an optimistic link makes it from
// the pull request picked.
export type Line = {
	repositoryId: RepositoryId;
	owner: string;
	name: string;
	number: number;
	pull: Pull | null;
};

// The links as shown, and why GitHub couldn't be asked, if it couldn't.
export type Shown = Loaded<{ lines: Line[]; problem: string | null }>;

// What an action changes on screen before the app answers.
export type Change = { kind: "link"; pull: Pull } | { kind: "unlink"; key: string };

// The links as the app answered them, as the field shows them.
export function shownOf(links: Loaded<PullLinks>): Shown {
	if (links.state !== "ready") return links;
	const lines = links.data.pulls.map(({ repositoryId, owner, name, number, pull }) => ({
		repositoryId,
		owner,
		name,
		number,
		pull,
	}));
	return { state: "ready", data: { lines, problem: links.data.problem } };
}

// `shown` with `made` applied, as React's `useOptimistic` applies it to each fresh answer while
// the action is pending, so it is idempotent: a pull request linked is added once, after the
// others, and only if it isn't there yet (the fresh answer may hold it); one unlinked is gone.
// Nothing changes while the links load.
//
// | shown        | made            | result           |
// | ------------ | --------------- | ---------------- |
// | [#75]        | link #69        | [#75, #69]       |
// | [#75, #69]   | link #69        | [#75, #69]       |
// | [#75, #69]   | unlink #75      | [#69]            |
export function changed(shown: Shown, made: Change): Shown {
	if (shown.state !== "ready") return shown;
	const { lines, problem } = shown.data;
	if (made.kind === "unlink") {
		const kept = lines.filter((line) => keyOf(line) !== made.key);
		return { state: "ready", data: { lines: kept, problem } };
	}
	if (lines.some((line) => keyOf(line) === keyOf(made.pull))) return shown;
	const { repositoryId, owner, name, number } = made.pull;
	const added = { repositoryId, owner, name, number, pull: made.pull };
	return { state: "ready", data: { lines: [...lines, added], problem } };
}

// A pull request's key, its repository's id and its number: "r1#118".
export function keyOf(link: Pick<Line, "repositoryId" | "number">): string {
	return `${link.repositoryId}#${link.number}`;
}
