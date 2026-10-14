import { describe, expect, it } from "vitest";

import type { Captured } from "@/network";
import { reactionsIn } from "@/seen";

// A post's reaction state as LinkedIn's web app answers it when the feed loads (plain), trimmed
// from Downloads/www.linkedin.com-3.har.
function plain(activityId: string, state: string): string {
	return `{"key":{"key":{"value":{"$case":"id","id":"confirmedReactionState-urn:li:activity:${activityId}"}}},"value":{"$case":"stringValue","stringValue":"${state}"}}`;
}

// The same as a post page opened directly carries it, in the strings it embeds its data in.
function escaped(activityId: string, state: string): string {
	return plain(activityId, state).replaceAll('"', '\\"');
}

// One of the page's bindings of the state, which names it without giving its value.
const BINDING =
	'{"$case":"bindableString","bindableString":{"key":{"key":{"value":{"$case":"id","id":"reactionState-urn:li:activity:7515701586623561729"}}}},"b":{"stringValue":"Like"}}';

function answer(overrides: Partial<Captured>): Captured {
	return {
		kind: "page",
		method: "GET",
		url: "https://www.linkedin.com/feed/",
		status: 200,
		requestBody: null,
		responseBody: null,
		startedAt: 1,
		finishedAt: 2,
		...overrides,
	};
}

describe("reactionsIn", () => {
	it("reads the reaction the user gave a post opened directly", () => {
		const page = answer({
			url: "https://www.linkedin.com/posts/shreefentsar_share-7515701585461559296-Rc-U/",
			responseBody: `<script>self.__next_f.push([1,"${escaped("7515701586623561729", "Interest")}${BINDING}"])</script>`,
		});

		expect(reactionsIn(page)).toEqual([
			{
				kind: "post",
				linkedinId: "7515701586623561729",
				made: { part: "reaction", reaction: "insightful" },
			},
		]);
	});

	it("reads every post of a feed page, a post not reacted to as the reaction taken back", () => {
		const feed = answer({
			responseBody: `5:${plain("7515481214984712192", "Default")}\n6:${plain("7473004203632914447", "Praise")}`,
		});

		expect(reactionsIn(feed)).toEqual([
			{ kind: "post", linkedinId: "7515481214984712192", made: { part: "unreaction" } },
			{
				kind: "post",
				linkedinId: "7473004203632914447",
				made: { part: "reaction", reaction: "celebrate" },
			},
		]);
	});

	it("reads a post named by its share, a ugcPost or a share", () => {
		const shared = (urn: string) =>
			plain("1", "Like").replace("urn:li:activity:1", `urn:li:${urn}`);
		const page = answer({
			responseBody: `${shared("ugcPost:7514314028903628801")}\n${shared("share:7515701585461559296")}`,
		});

		expect(reactionsIn(page).map((seen) => seen.linkedinId)).toEqual([
			"7514314028903628801",
			"7515701585461559296",
		]);
	});

	it("names each of LinkedIn's six reactions as the app does", () => {
		const states = ["Like", "Praise", "Appreciation", "Empathy", "Interest", "Entertainment"];
		const feed = answer({ responseBody: states.map((state) => plain("1", state)).join("\n") });

		expect(reactionsIn(feed).map((seen) => seen.made)).toEqual([
			{ part: "reaction", reaction: "like" },
			{ part: "reaction", reaction: "celebrate" },
			{ part: "reaction", reaction: "support" },
			{ part: "reaction", reaction: "love" },
			{ part: "reaction", reaction: "insightful" },
			{ part: "reaction", reaction: "funny" },
		]);
	});

	it("reads nothing from a binding, a reaction it does not know, a failed answer or another site", () => {
		const body = plain("1", "Like");

		expect(reactionsIn(answer({ responseBody: BINDING }))).toEqual([]);
		expect(reactionsIn(answer({ responseBody: plain("1", "SuperLike") }))).toEqual([]);
		expect(reactionsIn(answer({ responseBody: body, status: 500 }))).toEqual([]);
		expect(reactionsIn(answer({ responseBody: body, url: "https://evil.example/feed" }))).toEqual(
			[],
		);
		expect(reactionsIn(answer({ responseBody: null }))).toEqual([]);
	});
});
