import { REACTIONS, type Reaction } from "@xsocial/common";
import { z } from "zod";

import { ago } from "@/ago";
import { leadUrl } from "@/linkedin";

/**
 * What LinkedIn's notifications page (linkedin.com/notifications/) tells of people answering the
 * user's comments: reacting to one ("Jane Doe liked your comment."), or replying to it ("Jane
 * Doe replied to your comment.", or "…mentioned you in a comment." for a reply that names the
 * user). The service worker records each in the app on the comment it answers (record.ts,
 * `record_response`), and the panel shows the activities those comments are on
 * (panel/notified.ts).
 *
 * LinkedIn names its CSS classes and keys with generated hashes, so nothing here relies on a
 * class or a key. Each notification is a card holding a headline and, last, a link to what it
 * is about, saying the headline's words again, whose query says what kind it is and names the
 * comments as LinkedIn's own URNs (fixtures/notifications/en/page.html):
 *
 *   <a href="https://www.linkedin.com/in/heshamibrahimm10/"><figure>…picture…</figure></a>
 *   <p><strong>Hesham Ibrahim</strong> loved your comment.</p>         ← the headline
 *   <p>Exactly. And the cost of the three who left…</p>                ← the user's comment
 *   <hr role="presentation">
 *   <p>He hit 120% of his target…</p>                                  ← the post it is on
 *   <p>2 reactions • 1 comment</p>
 *   <p>5m</p>                                                          ← about when
 *   <a href="https://www.linkedin.com/feed/?highlightedUpdateType=REACTED_TO_YOUR_COMMENT
 *      &commentUrn=urn:li:comment:7531983476967800832
 *      &dashCommentUrn=urn:li:fsd_comment:(7531983476967800832,urn:li:ugcPost:7531719186780282881)">
 *     <strong>Hesham Ibrahim</strong> loved your comment.</a>
 *
 * Until November 2026 the headline was marked `componentkey="notification-card-headline_…"`;
 * it no longer is, so it is found by its words, the link's. A reply's card shows the reply where
 * a reaction's shows the user's comment, and its link names the reply too (`dashReplyUrn`).
 * Other notifications (posts, reposts, profile views, "people are engaging with…") are passed
 * over.
 */

/**
 * What the user's comment got in answer to it: a reaction, `null` when LinkedIn does not say
 * which ("Mahesh Saini and 1 other reacted to your comment."), or a reply, as the comment `urn`.
 */
const ResponseSchema = z.discriminatedUnion("part", [
	z.strictObject({ part: z.literal("reaction"), reaction: z.enum(REACTIONS).nullable() }),
	z.strictObject({ part: z.literal("reply"), text: z.string(), urn: z.string() }),
]);
export type Response = z.infer<typeof ResponseSchema>;

/**
 * One notification of a response to the user's comment, as `record_response` takes it
 * (src-tauri/src/state.rs, `Notified`). A schema, as the service worker hears it from the page
 * that reads it (offscreen.ts):
 *
 *   { commentUrn: "urn:li:comment:(ugcPost:7531719186780282881,7531983476967800832)",
 *     commentText: "Exactly. And the cost of the three who left never shows up in his 120%.",
 *     response: { part: "reaction", reaction: "love" },
 *     by: { name: "Hesham Ibrahim", url: "https://www.linkedin.com/in/heshamibrahimm10" },
 *     madeAt: 1795764900000 }
 */
export const NotifiedSchema = z.strictObject({
	commentUrn: z.string(),
	/** The user's comment as the card shows it; null when it does not (a reply's card). */
	commentText: z.string().nullable(),
	response: ResponseSchema,
	by: z.strictObject({ name: z.string(), url: z.string().nullable() }),
	madeAt: z.number(),
});
export type Notified = z.infer<typeof NotifiedSchema>;

/** The kinds of notification about the user's comments, as LinkedIn names them in the link. */
const REACTED = "REACTED_TO_YOUR_COMMENT";
const REPLIED = "REPLIED_TO_YOUR_COMMENT";
const MENTIONED = "MENTIONED_YOU_IN_THIS";

/** Where LinkedIn's pages are, to read a link written without one. */
const LINKEDIN_ORIGIN = "https://www.linkedin.com";

/**
 * Reads every response to the user's comments the page's notifications tell, in the page's
 * order (the newest first), its time reckoned back from `now`, when the page was read.
 *
 *   readNotifications(<a card "Hesham Ibrahim loved your comment." from 5m ago>, now)
 *   → [{ commentUrn: "urn:li:comment:(ugcPost:7531…,7531…)", response: { part: "reaction",
 *        reaction: "love" }, by: { name: "Hesham Ibrahim", … }, madeAt: now - 300_000, … }]
 *   readNotifications(<only posts and profile views>, now) → []
 */
export function readNotifications(html: string, now: number): Notified[] {
	const page = new DOMParser().parseFromString(html, "text/html");
	return [...page.querySelectorAll('a[href*="highlightedUpdateType="]')].flatMap((link) => {
		const notified = readCard(link, now);
		if (notified === null) return [];
		return [notified];
	});
}

/**
 * Lists the comments the notifications answer, each once, in the page's order: what the panel
 * asks the app for (`activities_for_comments`).
 *
 *   [liked comment A, replied to comment B, celebrated comment A] → [A, B]
 */
export function listAnsweredComments(notifications: Notified[]): string[] {
	return [...new Set(notifications.map((notified) => notified.commentUrn))];
}

/**
 * Reads the response the card of `link` tells; null for any other notification, or one missing
 * what a response needs (who, when, the comment, a reply's text).
 */
function readCard(link: Element, now: number): Notified | null {
	const query = readQuery(link);
	if (query === null) return null;
	const kind = query.get("highlightedUpdateType");
	const card = findCard(link);
	if (card === null) return null;
	const name = readText(card.headline.querySelector("strong"));
	const madeAt = readMadeAt(card.element, now);
	if (name === "" || madeAt === null) return null;
	const by = { name, url: readProfile(card.element) };
	const [first, second] = listSnippets(card, link);
	const reply = convertDashUrn(query.get("dashReplyUrn"));
	if (kind === REACTED) {
		// A reaction to the user's reply in a thread names the reply as well; the reply is theirs.
		const comment = reply ?? convertDashUrn(query.get("dashCommentUrn"));
		if (comment === null) return null;
		const reaction = readReaction(readWords(card.headline));
		const response: Response = { part: "reaction", reaction };
		const commentText = chooseCommentText(first, second);
		return { commentUrn: comment, commentText, response, by, madeAt };
	}
	if (kind !== REPLIED && kind !== MENTIONED) return null;
	const comment = convertDashUrn(query.get("dashCommentUrn"));
	if (comment === null || reply === null || first === undefined) return null;
	const response: Response = { part: "reply", text: first, urn: reply };
	return { commentUrn: comment, commentText: null, response, by, madeAt };
}

/**
 * Chooses the user's comment among a reaction card's texts: the first, before the post it is
 * on. A lone text may be either (the comment on a post of only a picture, or the post under a
 * comment of only a picture), so it is not told.
 *
 *   "Exactly…", "He hit 120%…" → "Exactly…"
 *   "He hit 120%…"             → null
 */
function chooseCommentText(first: string | undefined, second: string | undefined): string | null {
	if (first === undefined || second === undefined) return null;
	return first;
}

/**
 * Reads the query of a notification's link: highlightedUpdateType, commentUrn, dashCommentUrn,
 * …; null for a link that is not one.
 */
function readQuery(link: Element): URLSearchParams | null {
	const href = link.getAttribute("href");
	if (href === null || !URL.canParse(href, LINKEDIN_ORIGIN)) return null;
	return new URL(href, LINKEDIN_ORIGIN).searchParams;
}

/** A notification's card: the element around it, and its headline within. */
type Card = { element: Element; headline: Element };

/**
 * Finds the card a notification's link closes: the nearest element around the link holding a
 * paragraph that says the link's words, its headline. The cards before it sit beside it, not
 * around it, so the first such element is its own card. Null for a link with no words, or no
 * such paragraph.
 *
 *   <a>Hesham Ibrahim loved your comment.</a>, under a card with
 *   <p>Hesham Ibrahim loved your comment.</p> → that card, and that paragraph
 */
function findCard(link: Element): Card | null {
	const headlineWords = readWords(link);
	if (headlineWords === "") return null;
	let around = link.parentElement;
	while (around !== null) {
		const headline = findParagraphSaying(around, headlineWords);
		if (headline !== null) return { element: around, headline };
		around = around.parentElement;
	}
	return null;
}

/** Finds the first paragraph in `element` whose words are `words`; null when none is. */
function findParagraphSaying(element: Element, words: string): Element | null {
	const paragraph = [...element.querySelectorAll("p")].find(
		(candidate) => readWords(candidate) === words,
	);
	return paragraph ?? null;
}

/**
 * Converts a comment's URN as the notification's link gives it, the comment's id first, into
 * the app's form; null for none, or another form.
 *
 *   "urn:li:fsd_comment:(7531983476967800832,urn:li:ugcPost:7531719186780282881)"
 *     → "urn:li:comment:(ugcPost:7531719186780282881,7531983476967800832)"
 *   "urn:li:fsd_comment:(7531684201771851776,urn:li:activity:7531621784383557632)"
 *     → "urn:li:comment:(activity:7531621784383557632,7531684201771851776)"
 *   null, "urn:li:comment:7531983476967800832" → null
 */
function convertDashUrn(dashUrn: string | null): string | null {
	const match = dashUrn?.match(/^urn:li:fsd_comment:\((\d+),urn:li:(\w+):(\d+)\)$/);
	if (!match) return null;
	const [, comment, namespace, post] = match;
	return `urn:li:comment:(${namespace}:${post},${comment})`;
}

/**
 * Lists the texts a card shows below its headline, in order: for a reaction, the user's
 * comment then the post it is on; for a reply, the reply then the post. The counts ("2
 * reactions • 1 comment"), the time, and anything in the link are left out.
 *
 *   headline, "Exactly…", "He hit 120%…", "2 reactions • 1 comment", "5m" → ["Exactly…", "He hit 120%…"]
 */
function listSnippets(card: Card, link: Element): string[] {
	return [...card.element.querySelectorAll("p")]
		.filter((p) => card.headline.compareDocumentPosition(p) & Node.DOCUMENT_POSITION_FOLLOWING)
		.filter((p) => !link.contains(p))
		.map(readText)
		.filter((words) => words !== "" && !COUNTS.test(words) && ago(words) === null);
}

/** A card's counts of what its post got: "11 reactions • 3 comments", "1 reaction", "2 comments". */
const COUNTS =
	/^[\d,.]+[KM]? (reactions?|comments?|reposts?)( • [\d,.]+[KM]? (comments?|reposts?))*$/;

/**
 * Reads about when the card's notification happened, reckoned back from `now` (ago.ts); null
 * when the card shows no time.
 *
 *   "now" → now      "5m" → now - 5 minutes      "19h" → now - 19 hours      "3mo" → now - 90 days
 */
function readMadeAt(card: Element, now: number): number | null {
	const before = [...card.querySelectorAll("p")]
		.map(readText)
		.map(ago)
		.find((milliseconds): milliseconds is number => milliseconds !== null);
	if (before === undefined) return null;
	return now - before;
}

/**
 * Reads the reaction a headline names, by LinkedIn's words for it; null when it names none.
 *
 *   "Ahmed Nagib liked your comment."                     → "like"
 *   "Hesham Ibrahim loved your comment."                  → "love"
 *   "Mina Fahmi found your comment insightful."           → "insightful"
 *   "Mahesh Saini and 1 other reacted to your comment."   → null
 */
function readReaction(headline: string): Reaction | null {
	const named = REACTION_WORDS.find(([words]) => headline.includes(words));
	if (named === undefined) return null;
	return named[1];
}

/** LinkedIn's words for each reaction in a headline, and the reaction they name. */
const REACTION_WORDS: [string, Reaction][] = [
	["liked your comment", "like"],
	["celebrated your comment", "celebrate"],
	["appreciated your comment", "support"],
	["supported your comment", "support"],
	["loved your comment", "love"],
	["found your comment insightful", "insightful"],
	["found your comment funny", "funny"],
];

/**
 * Reads the profile of the person who answered: the first in the card, around their picture; in
 * the app's form, null when the card links none.
 */
function readProfile(card: Element): string | null {
	const href = card.querySelector('a[href*="/in/"]')?.getAttribute("href");
	if (!href || !URL.canParse(href, LINKEDIN_ORIGIN)) return null;
	return leadUrl(new URL(href, LINKEDIN_ORIGIN).href);
}

/**
 * Reads an element's text as it shows, trimmed; empty for none. Spacing inside is kept, as a
 * comment's paragraphs show in it as runs of spaces.
 */
function readText(element: Element | null): string {
	return (element?.textContent ?? "").trim();
}

/**
 * Reads an element's words, each run of spaces made one, to compare two texts laid out apart:
 * "Hesham Ibrahim<span> </span>loved your comment." and "Hesham Ibrahim loved  your comment."
 * read the same.
 */
function readWords(element: Element): string {
	return readText(element).replace(/\s+/g, " ");
}
