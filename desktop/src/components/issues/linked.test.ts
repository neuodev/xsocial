import { RepositoryIdSchema } from "@xsocial/common";
import { describe, expect, it } from "vitest";

import type { Pull, PullLinks } from "@/api";
import { type Change, changed, keyOf, type Shown, shownOf } from "@/components/issues/linked";

/** The repository acme/app, its id "app", every pull request here is in. */
const APP = RepositoryIdSchema.parse("app");

// A pull request of acme/app numbered `number`, merged.
function pull(number: number): Pull {
	return {
		repositoryId: APP,
		owner: "acme",
		name: "app",
		number,
		title: `PR ${number}`,
		state: "merged",
		url: `https://github.com/acme/app/pull/${number}`,
		author: null,
		headRef: "feat/pulls",
		baseRef: "main",
		headSha: "9f3c",
		additions: 1,
		deletions: 1,
		changedFiles: 1,
		createdAt: 1,
		updatedAt: 1,
	};
}

// What the app answers for an issue linked to `numbers`, in that order.
function answered(...numbers: number[]): PullLinks {
	const pulls = numbers.map((number) => ({
		repositoryId: APP,
		owner: "acme",
		name: "app",
		number,
		linkedBy: "jane",
		linkedAt: 1,
		pull: pull(number),
	}));
	return { pulls, problem: null };
}

// The numbers shown, in order; null while they load.
function numbers(shown: Shown): number[] | null {
	if (shown.state !== "ready") return null;
	return shown.data.lines.map((line) => line.number);
}

const ready = (links: PullLinks) => shownOf({ state: "ready", data: links });

describe("changed", () => {
	it("shows a pull request linked after the others", () => {
		expect(numbers(changed(ready(answered(75)), { kind: "link", pull: pull(69) }))).toEqual([
			75, 69,
		]);
	});

	it("adds it once, as the fresh answer holding it is changed again", () => {
		const fresh = ready(answered(75, 69));

		expect(numbers(changed(fresh, { kind: "link", pull: pull(69) }))).toEqual([75, 69]);
	});

	it("takes a pull request unlinked away, from the answer and from a fresh one alike", () => {
		const unlink: Change = { kind: "unlink", key: keyOf({ repositoryId: APP, number: 75 }) };

		expect(numbers(changed(ready(answered(75, 69)), unlink))).toEqual([69]);
		expect(numbers(changed(ready(answered(69)), unlink))).toEqual([69]);
	});

	it("changes nothing while the links load", () => {
		expect(changed({ state: "loading" }, { kind: "link", pull: pull(69) })).toEqual({
			state: "loading",
		});
	});
});
