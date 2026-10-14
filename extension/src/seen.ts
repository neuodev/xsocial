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
// And the user's own comments among those the page shows (`commentsIn`). No reposts: the page
// shows no state for one.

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

// A comment on a post as the page renders it: its block starts with its URN, which names the post
// (by its activity, or by its ugcPost for a post shared that way) and the comment, and the next
// comment's block ends it.
//
//   <div … componentkey="replaceableComment_urn:li:comment:(activity:7514376744083030019,7514490210546499584)">
//     … <span>Ahmed Ghait Premium Profile You</span> … <span> • You</span> …
//     <span tabindex="-1" data-testid="expandable-text-box">Use branch protection …</span></p> …
const COMMENT =
	/componentkey="replaceableComment_(urn:li:comment:\((?:activity|ugcPost):(\d+),(\d+)\))"/g;

// The mark of the user's own comment, where another person's shows their degree (" • 1st"),
// at the end of its span. The server writes it in one span, the page as rendered splits off its
// leading space, and a space may be a non-breaking one:
//
//   <span class="hcbk…"> • You</span>
//   <span class="gflk…"> </span>• You</span>
//   <span>&nbsp;</span>•&nbsp;You</span>
const MINE = /•(?:\s|&nbsp;)*You<\/span>/;

// The comment's text, as the page shows it, up to the end of its paragraph.
const TEXT = /data-testid="expandable-text-box">([\s\S]*?)<\/span><\/p>/;

// The user's own comments among those a LinkedIn page shows, each as made on the post it is on,
// with its URN, so the app records one the live reader missed, once (a comment it has already,
// by URN or by its words, is not recorded again). Only from a page as rendered: the feed's and
// the web app's answers carry no comments in this form. Only those the page loads (its first
// comments), as LinkedIn shows them in English ("You").
//
//   the post page above → [{ kind: "post", linkedinId: "7514376744083030019",
//                            made: { part: "comment", text: "Use branch protection …",
//                                    urn: "urn:li:comment:(activity:7514376744083030019,7514490210546499584)" } }]
//   a comment "…(ugcPost:7515394705287716864,…)" → linkedinId "7515394705287716864", the post's
//                            share, by which the app finds it as well
//   a page without a comment of the user's → []
export function commentsIn(request: Captured): Engaged[] {
	const body = request.responseBody;
	if (request.kind !== "page" || body === null || !isLinkedIn(request.url)) return [];
	const starts = [...body.matchAll(COMMENT)];
	const found = starts.flatMap((start, at): Engaged[] => {
		const [, urn, postId] = start;
		if (urn === undefined || postId === undefined) return [];
		const end = starts.at(at + 1)?.index ?? body.length;
		const block = body.slice(start.index, end);
		if (!MINE.test(block)) return [];
		const [, html] = TEXT.exec(block) ?? [];
		if (html === undefined) return [];
		const text = plain(html);
		if (text === "") return [];
		return [{ kind: "post", linkedinId: postId, made: { part: "comment", text, urn } }];
	});
	// A comment the page renders twice (once as it loads, once as it settles) is one.
	return [...new Map(found.map((engaged) => [urnOf(engaged), engaged])).values()];
}

// How many comments a page shows, the user's and others', for the log: a post's page showing
// comments but none read means LinkedIn changed how it marks them. Null for anything but a page.
//
//   the post page above → 6
//   a request's answer  → null
export function shownComments(request: Captured): number | null {
	const body = request.responseBody;
	if (request.kind !== "page" || body === null) return null;
	return [...body.matchAll(COMMENT)].length;
}

// A comment's URN, to tell comments apart; a found comment always has one.
function urnOf(engaged: Engaged): string | null {
	if (engaged.made.part !== "comment") return null;
	return engaged.made.urn;
}

// HTML's entities, as LinkedIn writes them in text, and what they stand for.
const ENTITIES = new Map([
	["amp", "&"],
	["lt", "<"],
	["gt", ">"],
	["quot", '"'],
	["apos", "'"],
	["nbsp", " "],
]);

// A comment's text from its HTML: line breaks kept, tags (links, mentions) reduced to their
// words, entities decoded, and the "… more" button the page adds at the end of a long one
// dropped.
//
//   "Well said, <a href=…>Jane</a>!<br>See you"  → "Well said, Jane!\nSee you"
//   "Q&amp;A &#x1F44F; &#128079;"               → "Q&A 👏 👏"
//   "A long one<button …><span>…</span><span> more</span></button>" → "A long one"
export function plain(html: string): string {
	return html
		.replace(/<button[\s\S]*?<\/button>/gi, "")
		.replace(/<br\s*\/?>/gi, "\n")
		.replace(/<[^>]*>/g, "")
		.replace(/&(#x[0-9a-f]+|#\d+|\w+);/gi, (entity, name: string) => decoded(entity, name))
		.trim();
}

// One entity's character; one it does not know stays as it was written.
function decoded(entity: string, name: string): string {
	if (/^#x/i.test(name)) return String.fromCodePoint(Number.parseInt(name.slice(2), 16));
	if (name.startsWith("#")) return String.fromCodePoint(Number.parseInt(name.slice(1), 10));
	return ENTITIES.get(name.toLowerCase()) ?? entity;
}

function isLinkedIn(url: string): boolean {
	return URL.canParse(url) && new URL(url).hostname.endsWith("linkedin.com");
}
