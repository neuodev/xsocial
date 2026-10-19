import type { Reaction } from "@xsocial/common";

import { leadUrl } from "@/linkedin";

// What LinkedIn's notifications page (linkedin.com/notifications/) tells of people answering the
// user's comments: reacting to one ("Jane Doe liked your comment."), or replying to it ("Jane
// Doe replied to your comment.", or "…mentioned you in a comment." for a reply that names the
// user). The service worker records each in the app on the comment it answers (record.ts,
// `record_response`), and the panel shows the activities those comments are on
// (panel/notifications.tsx).
//
// LinkedIn names its CSS classes with generated hashes, so nothing here relies on a class. Each
// notification is a card holding a headline and, last, a link to what it is about, whose query
// says what kind it is and names the comments as LinkedIn's own URNs:
//
//   <a href="https://www.linkedin.com/in/anagib/"><figure>…picture…</figure></a>
//   <p componentkey="notification-card-headline_…"><strong>Ahmed Nagib</strong> liked your comment.</p>
//   <p>Nice one ya Ahmed. I worked on an EdTech product myself…</p>   ← the user's comment
//   <hr role="presentation">
//   <p>That's why we built Xplain AI…</p>                             ← the post it is on
//   <p>11 reactions • 3 comments</p>
//   <p>1d</p>                                                          ← about when
//   <a href="https://www.linkedin.com/feed/?highlightedUpdateType=REACTED_TO_YOUR_COMMENT
//      &commentUrn=urn:li:comment:7516610787713548288
//      &dashCommentUrn=urn:li:fsd_comment:(7516610787713548288,urn:li:ugcPost:7516386688269733891)">
//
// A reply's card shows the reply where a reaction's shows the user's comment, and its link
// names the reply too (`dashReplyUrn`). Other notifications (posts, profile views, "people are
// engaging with…") are passed over.

// What the user's comment got in answer to it: a reaction, `null` when LinkedIn does not say
// which ("Mahesh Saini and 1 other reacted to your comment."), or a reply, as the comment `urn`.
export type Response =
	| { part: "reaction"; reaction: Reaction | null }
	| { part: "reply"; text: string; urn: string };

// One notification of a response to the user's comment, as `record_response` takes it
// (src-tauri/src/state.rs, `Notified`):
//
//   { commentUrn: "urn:li:comment:(ugcPost:7516386688269733891,7516610787713548288)",
//     commentText: "Nice one ya Ahmed. I worked on an EdTech product myself…",
//     response: { part: "reaction", reaction: "like" },
//     by: { name: "Ahmed Nagib", url: "https://www.linkedin.com/in/anagib" },
//     madeAt: 1791000000000 }
export type Notified = {
	commentUrn: string;
	// The user's comment as the card shows it; null when it does not (a reply's card).
	commentText: string | null;
	response: Response;
	by: { name: string; url: string | null };
	madeAt: number;
};

// The kinds of notification about the user's comments, as LinkedIn names them in the link.
const REACTED = "REACTED_TO_YOUR_COMMENT";
const REPLIED = "REPLIED_TO_YOUR_COMMENT";
const MENTIONED = "MENTIONED_YOU_IN_THIS";

const HEADLINE = 'p[componentkey^="notification-card-headline_"]';

// Every response to the user's comments the page's notifications tell, in the page's order
// (the newest first), its time reckoned back from `now`, when the page was read.
//
//   notificationsIn(<a card "Ahmed Nagib liked your comment." from 1d ago>, now)
//   → [{ commentUrn: "urn:li:comment:(ugcPost:7516…,7516…)", response: { part: "reaction",
//        reaction: "like" }, by: { name: "Ahmed Nagib", … }, madeAt: now - 86_400_000, … }]
//   notificationsIn(<only posts and profile views>, now) → []
export function notificationsIn(html: string, now: number): Notified[] {
	const page = new DOMParser().parseFromString(html, "text/html");
	return [...page.querySelectorAll('a[href*="highlightedUpdateType="]')].flatMap((link) => {
		const notified = readCard(link, now);
		if (notified === null) return [];
		return [notified];
	});
}

// The comments the notifications answer, each once, in the page's order: what the panel asks
// the app for (`activities_for_comments`).
//
//   [liked comment A, replied to comment B, celebrated comment A] → [A, B]
export function commentsOf(notified: Notified[]): string[] {
	return [...new Set(notified.map((one) => one.commentUrn))];
}

// The response the card of `link` tells; null for any other notification, or one missing what
// a response needs (who, when, the comment, a reply's text).
function readCard(link: Element, now: number): Notified | null {
	const query = queryOf(link);
	if (query === null) return null;
	const kind = query.get("highlightedUpdateType");
	const card = cardOf(link);
	const headline = card?.querySelector(HEADLINE);
	if (!card || !headline) return null;
	const name = text(headline.querySelector("strong"));
	const madeAt = timeOf(card, now);
	if (name === "" || madeAt === null) return null;
	const by = { name, url: profileOf(card) };
	const [first, second] = snippets(card, headline, link);
	const reply = urnOf(query.get("dashReplyUrn"));
	if (kind === REACTED) {
		// A reaction to the user's reply in a thread names the reply as well; the reply is theirs.
		const comment = reply ?? urnOf(query.get("dashCommentUrn"));
		if (comment === null) return null;
		const response: Response = { part: "reaction", reaction: reactionOf(text(headline)) };
		return { commentUrn: comment, commentText: commentText(first, second), response, by, madeAt };
	}
	if (kind !== REPLIED && kind !== MENTIONED) return null;
	const comment = urnOf(query.get("dashCommentUrn"));
	if (comment === null || reply === null || first === undefined) return null;
	const response: Response = { part: "reply", text: first, urn: reply };
	return { commentUrn: comment, commentText: null, response, by, madeAt };
}

// The user's comment among a reaction card's texts: the first, before the post it is on. A
// lone text may be either (the comment on a post of only a picture, or the post under a comment
// of only a picture), so it is not told.
//
//   "Nice one…", "That's why…" → "Nice one…"
//   "That's why…"              → null
function commentText(first: string | undefined, second: string | undefined): string | null {
	if (first === undefined || second === undefined) return null;
	return first;
}

// The query of a notification's link: highlightedUpdateType, commentUrn, dashCommentUrn, …;
// null for a link that is not one.
function queryOf(link: Element): URLSearchParams | null {
	const href = link.getAttribute("href");
	if (href === null || !URL.canParse(href, "https://www.linkedin.com")) return null;
	return new URL(href, "https://www.linkedin.com").searchParams;
}

// The card a notification's link closes: the nearest element around it that holds a headline,
// which is its own card's, as the cards before it sit beside it, not around it.
function cardOf(link: Element): Element | null {
	let around = link.parentElement;
	while (around !== null && around.querySelector(HEADLINE) === null) around = around.parentElement;
	return around;
}

// A comment's URN as the app names it, from the one the notification's link gives, which puts
// the comment's id first:
//
//   "urn:li:fsd_comment:(7516610787713548288,urn:li:ugcPost:7516386688269733891)"
//     → "urn:li:comment:(ugcPost:7516386688269733891,7516610787713548288)"
//   "urn:li:fsd_comment:(7517924698068791296,urn:li:activity:7517479559219392512)"
//     → "urn:li:comment:(activity:7517479559219392512,7517924698068791296)"
//   null, "urn:li:comment:7516610787713548288" → null
function urnOf(dash: string | null): string | null {
	const match = dash?.match(/^urn:li:fsd_comment:\((\d+),urn:li:(\w+):(\d+)\)$/);
	if (!match) return null;
	const [, comment, namespace, post] = match;
	return `urn:li:comment:(${namespace}:${post},${comment})`;
}

// The texts a card shows below its headline, in order: for a reaction, the user's comment then
// the post it is on; for a reply, the reply then the post. The counts ("11 reactions • 3
// comments"), the time, and anything in the link are left out.
//
//   headline, "Nice one…", "That's why…", "11 reactions • 3 comments", "1d" → ["Nice one…", "That's why…"]
function snippets(card: Element, headline: Element, link: Element): string[] {
	return [...card.querySelectorAll("p")]
		.filter((p) => headline.compareDocumentPosition(p) & Node.DOCUMENT_POSITION_FOLLOWING)
		.filter((p) => !link.contains(p))
		.map(text)
		.filter((words) => words !== "" && !COUNTS.test(words) && !AGO.test(words));
}

// A card's counts of what its post got: "11 reactions • 3 comments", "1 reaction", "2 comments".
const COUNTS =
	/^[\d,.]+[KM]? (reactions?|comments?|reposts?)( • [\d,.]+[KM]? (comments?|reposts?))*$/;

// How long ago LinkedIn says something happened: "now", "12m", "7h", "1d", "2w", "3mo", "1yr".
const AGO = /^(now|\d+(s|m|h|d|w|mo|yr|y))$/;

const MINUTE = 60 * 1000;
const DAY = 24 * 60 * MINUTE;
const UNITS = {
	s: 1000,
	m: MINUTE,
	h: 60 * MINUTE,
	d: DAY,
	w: 7 * DAY,
	mo: 30 * DAY,
	yr: 365 * DAY,
	y: 365 * DAY,
};

// About when the card's notification happened, reckoned back from `now`: as precise as LinkedIn
// says it, so "1d" is any time between one and two days ago, read as one. Null when the card
// shows no time.
//
//   "now" → now      "12m" → now - 12 minutes      "1d" → now - 1 day      "3mo" → now - 90 days
function timeOf(card: Element, now: number): number | null {
	const said = [...card.querySelectorAll("p")]
		.map(text)
		.map(ago)
		.find((before): before is number => before !== null);
	if (said === undefined) return null;
	return now - said;
}

// How many milliseconds ago `said` is; null for words that are no time.
//
//   "now" → 0      "12m" → 720000      "1d" → 86400000      "11 reactions" → null
function ago(said: string): number | null {
	if (said === "now") return 0;
	const match = said.match(/^(\d+)(s|m|h|d|w|mo|yr|y)$/);
	const unit = match?.at(2);
	if (!match || unit === undefined || !isUnit(unit)) return null;
	return Number(match.at(1)) * UNITS[unit];
}

function isUnit(unit: string): unit is keyof typeof UNITS {
	return unit in UNITS;
}

// The reaction a headline names, by LinkedIn's words for it; null when it names none.
//
//   "Ahmed Nagib liked your comment."                     → "like"
//   "Ahmed Fathi appreciated your comment."               → "support"
//   "Mina Fahmi found your comment insightful."           → "insightful"
//   "Mahesh Saini and 1 other reacted to your comment."   → null
export function reactionOf(headline: string): Reaction | null {
	const said = REACTION_WORDS.find(([words]) => headline.includes(words));
	if (said === undefined) return null;
	return said[1];
}

const REACTION_WORDS: [string, Reaction][] = [
	["liked your comment", "like"],
	["celebrated your comment", "celebrate"],
	["appreciated your comment", "support"],
	["supported your comment", "support"],
	["loved your comment", "love"],
	["found your comment insightful", "insightful"],
	["found your comment funny", "funny"],
];

// The profile of the person who answered: the first in the card, around their picture; in the
// app's form, null when the card links none.
function profileOf(card: Element): string | null {
	const href = card.querySelector('a[href*="/in/"]')?.getAttribute("href");
	if (!href || !URL.canParse(href, "https://www.linkedin.com")) return null;
	return leadUrl(new URL(href, "https://www.linkedin.com").href);
}

// An element's text as it reads, trimmed; empty for none. Spacing inside is kept, as a comment's
// paragraphs show in it as runs of spaces.
function text(element: Element | null): string {
	return (element?.textContent ?? "").trim();
}
