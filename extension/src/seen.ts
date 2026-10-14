import type { Reaction } from "@xsocial/common";

import type { Engaged } from "@/engaged";
import type { Captured } from "@/network";

// What the user had already done on the posts LinkedIn shows, read from the page as it loads,
// so an action the live reader (engaged.ts) missed is still recorded: the extension was not
// running, the tab was not being recorded, or LinkedIn's answer was lost.
//
// Every post LinkedIn renders carries the state of its reaction button, in the page itself
// (escaped, as the page embeds its data in strings) when a post is opened directly, and in its
// web app's answers (plain) when the feed or a post is loaded within LinkedIn:
//
//   {"key":{"key":{"value":{"$case":"id",
//     "id":"confirmedReactionState-urn:li:activity:7515701586623561729"}}},
//    "value":{"$case":"stringValue","stringValue":"Interest"}}
//
// "Default" when the user has not reacted, else LinkedIn's name of their reaction. Each post's
// state is given once; the page's other mentions of it are bindings, which this does not match.
// Seen in captures of a post page and the feed (Downloads/www.linkedin.com-3.har).
//
// Only reactions: the page shows no state for a repost, and only the first page of a post's
// comments.

// A post's confirmed reaction state and its value, plain or escaped (`\"` for `"`). The post is
// named by its activity, or by its share (a ugcPost or a share), as LinkedIn names it in the
// user's actions on it (engaged.ts); the app finds it by either.
const STATE =
	/confirmedReactionState-urn:li:(?:activity|ugcPost|share):(\d+)\\*"\}\}\},\\*"value\\*":\{\\*"\$case\\*":\\*"stringValue\\*",\\*"stringValue\\*":\\*"(\w+)/g;

// LinkedIn's names of its reactions in these states, and ours (the names it shows).
const REACTIONS = new Map<string, Reaction>([
	["Like", "like"],
	["Praise", "celebrate"],
	["Appreciation", "support"],
	["Empathy", "love"],
	["Interest", "insightful"],
	["Entertainment", "funny"],
]);

// The reaction state of each post a LinkedIn answer shows: what the user reacted with, or the
// reaction taken back for one they have not reacted to; nothing for any other answer, a failed
// one, or a state it does not name (a new kind of reaction).
//
//   the post page above            → [{ kind: "post", linkedinId: "7515701586623561729",
//                                       made: { part: "reaction", reaction: "insightful" } }]
//   a feed page, a post at Default → [{ kind: "post", linkedinId: "…",
//                                       made: { part: "unreaction" } }]
//   GET …/voyager/api/me           → []
export function reactionsIn(request: Captured): Engaged[] {
	const body = request.responseBody;
	if (body === null || request.status < 200 || request.status >= 300) return [];
	if (!isLinkedIn(request.url)) return [];
	return [...body.matchAll(STATE)].flatMap(([, linkedinId, state]): Engaged[] => {
		if (linkedinId === undefined || state === undefined) return [];
		const made = madeOf(state);
		if (made === null) return [];
		return [{ kind: "post", linkedinId, made }];
	});
}

// What a reaction state says the user made: "Default" is no reaction; one of LinkedIn's six is
// that reaction; anything else is not read.
function madeOf(state: string): Engaged["made"] | null {
	if (state === "Default") return { part: "unreaction" };
	const reaction = REACTIONS.get(state);
	if (reaction === undefined) return null;
	return { part: "reaction", reaction };
}

function isLinkedIn(url: string): boolean {
	return URL.canParse(url) && new URL(url).hostname.endsWith("linkedin.com");
}
