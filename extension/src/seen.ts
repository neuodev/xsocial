import type { Reaction } from "@xsocial/common";

import { ago } from "@/ago";
import type { Engaged } from "@/engaged";
import { leadUrl } from "@/linkedin";
import type { Captured } from "@/network";
import type { Notified } from "@/notifications";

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
// And the user's own comments among those the page shows (`commentsIn`), the replies to them
// (`repliesToMineIn`), and everyone else's comments, to complete the replies the app has from
// notifications (`othersCommentsIn`). No reposts: the page shows no state for one.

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
	const found = blocksOf(request)
		.filter((comment) => comment.mine)
		.map(({ urn, postId, text }): Engaged => {
			return { kind: "post", linkedinId: postId, made: { part: "comment", text, urn } };
		});
	// A comment the page renders twice (once as it loads, once as it settles) is one.
	return [...new Map(found.map((engaged) => [urnOf(engaged), engaged])).values()];
}

// One comment as a page renders it, from its block (up to the next comment's): its URN, the
// post it is on, whether it is the user's own, its text, and the HTML of that text.
type Block = {
	urn: string;
	postId: string;
	mine: boolean;
	block: string;
	html: string;
	text: string;
};

// The comments a LinkedIn page shows, in its order, each with a text; none but from a page as
// rendered.
function blocksOf(request: Captured): Block[] {
	const body = request.responseBody;
	if (request.kind !== "page" || body === null || !isLinkedIn(request.url)) return [];
	const starts = [...body.matchAll(COMMENT)];
	return starts.flatMap((start, at): Block[] => {
		const [, urn, postId] = start;
		if (urn === undefined || postId === undefined) return [];
		const end = starts.at(at + 1)?.index ?? body.length;
		const block = body.slice(start.index, end);
		const [, html] = TEXT.exec(block) ?? [];
		if (html === undefined) return [];
		const text = plain(html);
		if (text === "") return [];
		return [{ urn, postId, mine: MINE.test(block), block, html, text }];
	});
}

// A comment someone else wrote, as a post's page shows it: its URN and its whole text, its lines
// kept; mirrors `ShownReply` in src-tauri/src/state.rs. The app completes those it has as
// replies to the user's comments, from LinkedIn's notifications (notifications.ts), which may
// show them cut short or on one line.
export type ShownReply = { urn: string; text: string };

// The comments of others among those a LinkedIn page shows, in its order, each once: the
// replies to the user's comments among them, for the app to complete (`complete_replies`).
// Only from a page as rendered, as `commentsIn`.
//
//   a post page with Mina's reply under the user's comment
//   → [{ urn: "urn:li:comment:(activity:7517479559219392512,7517935479871406081)",
//        text: "Ahmed Ghait\nI respect your perspective, and I can see your point.\n\nYou're right…" }]
//   a page with the user's comments alone → []
export function othersCommentsIn(request: Captured): ShownReply[] {
	const found = blocksOf(request)
		.filter((comment) => !comment.mine)
		.map(({ urn, text }) => ({ urn, text }));
	// A comment the page renders twice (once as it loads, once as it settles) is one.
	return [...new Map(found.map((reply) => [reply.urn, reply])).values()];
}

// The replies to the user's comments a post's page shows, as responses for the app to record
// (`record_response`): it adds one no notification told of, and completes one cut short.
//
// The page does not nest a reply in the comment it answers: its block comes after it, beside it.
// But LinkedIn opens a reply with a mention of the one it answers, so a comment of someone else
// that comes after one of the user's and opens with a link to the user's own profile (the one
// their comment links) is a reply to the nearest of the user's comments above it:
//
//   [user's comment C, as /in/neuodev] [Mina's "<a href=/in/neuodev>Ahmed Ghait</a><br>I respect…"]
//   → [{ commentUrn: C, commentText: C's text,
//        response: { part: "reply", text: "Ahmed Ghait\nI respect…", urn: Mina's },
//        by: { name: "Mina Fahmi", url: "https://www.linkedin.com/in/mina-fahmi98" },
//        madeAt: when the page was read - 59 minutes }]
//
// A reply that does not open with the mention (its writer took it out) is not told; its
// notification still is. One with no author's name or time shown is passed over.
export function repliesToMineIn(request: Captured): Notified[] {
	const found: Notified[] = [];
	let mine: Block | null = null;
	for (const comment of blocksOf(request)) {
		if (comment.mine) mine = comment;
		else if (mine !== null && opensWithMention(comment, mine)) {
			const reply = replyOf(comment, mine, request.finishedAt);
			if (reply !== null) found.push(reply);
		}
	}
	// A comment the page renders twice (once as it loads, once as it settles) is one.
	return [...new Map(found.map((reply) => [replyUrn(reply), reply])).values()];
}

// The profile a comment's block links first: its writer's, around their picture.
const WRITER = /href="(https:\/\/www\.linkedin\.com\/in\/[^"]+)"/;

// The link a comment's text opens with, the mention LinkedIn puts first in a reply.
const OPENING_LINK = /^(?:\s|<span[^>]*>)*<a [^>]*href="([^"]+)"/;

// A paragraph of a single text, as a comment's block shows its writer's headline and how long
// ago they wrote it:
//
//   <p class="…"><span>Regional Technical Recruiter…</span></p> … <p class="…"><span>59m</span></p>
const PARAGRAPH = /<p[^>]*><span[^>]*>([^<]+)<\/span><\/p>/g;

// The writer's name, as the button of the comment's options gives it, the same whatever their
// degree beside their name (which splits the name's own paragraph into parts), in English as
// `MINE`:
//
//   <button aria-label="View more options for Mina Fahmi’s comment.">
const WRITER_NAME = /aria-label="View more options for (.+?)[’']s comment\."/;

// Whether `comment` opens with a mention of the writer of `mine`, the user.
function opensWithMention(comment: Block, mine: Block): boolean {
	const [, user] = WRITER.exec(mine.block) ?? [];
	const [, mentioned] = OPENING_LINK.exec(comment.html) ?? [];
	if (user === undefined || mentioned === undefined) return false;
	return profileOf(user) !== null && profileOf(user) === profileOf(mentioned);
}

// `comment` as a reply to `mine`, its time reckoned back from `now`, when the page was read.
function replyOf(comment: Block, mine: Block, now: number): Notified | null {
	const [, url] = WRITER.exec(comment.block) ?? [];
	const [, named] = WRITER_NAME.exec(comment.block) ?? [];
	const before = [...comment.block.matchAll(PARAGRAPH)]
		.flatMap(([, words]) => (words === undefined ? [] : [ago(plain(words))]))
		.find((time): time is number => time !== null);
	if (url === undefined || named === undefined || before === undefined) return null;
	const name = plain(named);
	if (name === "") return null;
	return {
		commentUrn: mine.urn,
		commentText: mine.text,
		response: { part: "reply", text: comment.text, urn: comment.urn },
		by: { name, url: profileOf(url) },
		madeAt: now - before,
	};
}

// A profile in the app's form; null for a link that is not one.
function profileOf(href: string): string | null {
	return leadUrl(plain(href));
}

function replyUrn(notified: Notified): string | null {
	if (notified.response.part !== "reply") return null;
	return notified.response.urn;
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
