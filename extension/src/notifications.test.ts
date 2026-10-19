// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";

import { commentsOf, notificationsIn } from "@/notifications";

// When the page was read.
const NOW = 1_791_000_000_000;
const DAY = 24 * 60 * 60 * 1000;

// Two cards as LinkedIn's notifications page renders them, trimmed from
// Downloads/Notifications _ LinkedIn.html: their classes, keys and pictures left out, the rest
// as it is. Ahmed Nagib liked the user's comment on a post, then replied to it.
const LIKED = `<div><div><div><strong>Ahmed Nagib</strong><span> </span>liked your comment.</div><div><div><div><div><a href="https://www.linkedin.com/in/anagib/"><figure><img alt="View profile"></figure></a></div></div></div><div><div><div><p componentkey="notification-card-headline_b42885ab"><span><strong>Ahmed Nagib</strong><span> </span>liked your comment.</span></p></div></div><div><div><div><p><span>Nice one ya Ahmed. I worked on an EdTech product myself, and getting schools to adopt anything is the slow part.</span></p></div><hr role="presentation"><div><p><span>That’s why we built Xplain AI: an AI learning app made for children from day one.</span></p></div></div></div><p>11 reactions • 3 comments</p></div></div><div><div><div><div><p><span>1d</span></p></div><button type="button" aria-label="More options"></button></div></div></div></div><hr role="presentation"><a href="https://www.linkedin.com/feed/?highlightedUpdateUrn=urn%3Ali%3Aactivity%3A7516610840712609792&amp;highlightedUpdateType=REACTED_TO_YOUR_COMMENT&amp;origin=inapp&amp;showCommentBox=true&amp;commentUrn=urn%3Ali%3Acomment%3A7516610787713548288&amp;dashCommentUrn=urn%3Ali%3Afsd_comment%3A%287516610787713548288%2Curn%3Ali%3AugcPost%3A7516386688269733891%29"><div><strong>Ahmed Nagib</strong><span> </span>liked your comment.</div><div></div></a></div></div>`;

const REPLIED = `<div><div><div><strong>Ahmed Nagib</strong><span> </span>replied to your comment.</div><div><div><div><div><a href="https://www.linkedin.com/in/anagib/"><figure><img alt="View profile"></figure></a></div></div></div><div><div><div><p componentkey="notification-card-headline_1117862e"><span><strong>Ahmed Nagib</strong><span> </span>replied to your comment.</span></p></div></div><div><div><div><p><span><strong>Ahmed Ghait</strong><span> </span>Thanks! It was planned from the start, based on research.</span></p></div><hr role="presentation"><div><p><span>That’s why we built Xplain AI: an AI learning app made for children from day one.</span></p></div></div></div><p>11 reactions • 3 comments</p></div></div><div><div><div><div><p><span>1d</span></p></div><button type="button" aria-label="More options"></button></div></div></div></div><hr role="presentation"><a href="https://www.linkedin.com/feed/?highlightedUpdateUrn=urn%3Ali%3Aactivity%3A7517512751586418688&amp;highlightedUpdateType=REPLIED_TO_YOUR_COMMENT&amp;origin=inapp&amp;showCommentBox=true&amp;commentUrn=urn%3Ali%3Acomment%3A7516610787713548288&amp;replyUrn=7517512688768274432&amp;dashCommentUrn=urn%3Ali%3Afsd_comment%3A%287516610787713548288%2Curn%3Ali%3AugcPost%3A7516386688269733891%29&amp;dashReplyUrn=urn%3Ali%3Afsd_comment%3A%287517512688768274432%2Curn%3Ali%3AugcPost%3A7516386688269733891%29"><div><strong>Ahmed Nagib</strong><span> </span>replied to your comment.</div><div></div></a></div></div>`;

// The user's comment and Ahmed Nagib's reply, as the app names them.
const COMMENT = "urn:li:comment:(ugcPost:7516386688269733891,7516610787713548288)";
const REPLY = "urn:li:comment:(ugcPost:7516386688269733891,7517512688768274432)";
const NAGIB = { name: "Ahmed Nagib", url: "https://www.linkedin.com/in/anagib" };

// A card in the same shape: `who` and `what` in the headline, the texts under it, the time, and
// the link's query.
function card({
	who,
	what,
	texts,
	time = "7h",
	query,
}: {
	who: string;
	what: string;
	texts: string[];
	time?: string;
	query: string;
}): string {
	const shown = texts.map((words) => `<div><p><span>${words}</span></p></div>`);
	return `<div><div><a href="https://www.linkedin.com/in/someone/"><figure></figure></a><p componentkey="notification-card-headline_x"><span><strong>${who}</strong> ${what}</span></p><div>${shown.join('<hr role="presentation">')}</div><p>3 reactions • 2 comments</p><p><span>${time}</span></p><a href="https://www.linkedin.com/feed/?${query}"><div>${who} ${what}</div></a></div></div>`;
}

function page(...cards: string[]): string {
	return `<html><body><main><section>${cards.join("")}</section></main></body></html>`;
}

const ON_ACTIVITY =
	"highlightedUpdateType=REACTED_TO_YOUR_COMMENT&dashCommentUrn=urn%3Ali%3Afsd_comment%3A%287517924698068791296%2Curn%3Ali%3Aactivity%3A7517479559219392512%29";

describe("notificationsIn", () => {
	it("reads a reaction to the user's comment, with the comment as the card shows it", () => {
		expect(notificationsIn(page(LIKED), NOW)).toEqual([
			{
				commentUrn: COMMENT,
				commentText:
					"Nice one ya Ahmed. I worked on an EdTech product myself, and getting schools to adopt anything is the slow part.",
				response: { part: "reaction", reaction: "like" },
				by: NAGIB,
				madeAt: NOW - DAY,
			},
		]);
	});

	it("reads a reply to the user's comment, which the card shows in the comment's place", () => {
		expect(notificationsIn(page(REPLIED), NOW)).toEqual([
			{
				commentUrn: COMMENT,
				commentText: null,
				response: {
					part: "reply",
					text: "Ahmed Ghait Thanks! It was planned from the start, based on research.",
					urn: REPLY,
				},
				by: NAGIB,
				madeAt: NOW - DAY,
			},
		]);
	});

	it("reads each of LinkedIn's words for a reaction, and one it does not name", () => {
		const said = [
			"celebrated your comment.",
			"appreciated your comment.",
			"loved your comment.",
			"found your comment insightful.",
			"found your comment funny.",
			"and 1 other reacted to your comment.",
		];
		const cards = said.map((what) =>
			card({ who: "Mina Fahmi", what, texts: ["Agreed.", "The post"], query: ON_ACTIVITY }),
		);

		const reactions = notificationsIn(page(...cards), NOW).map((one) => one.response);

		expect(reactions).toEqual(
			["celebrate", "support", "love", "insightful", "funny", null].map((reaction) => ({
				part: "reaction",
				reaction,
			})),
		);
	});

	it("names a comment on a post by its activity as the app does", () => {
		const [read] = notificationsIn(
			page(
				card({
					who: "Mina Fahmi",
					what: "liked your comment.",
					texts: ["Agreed.", "Post"],
					query: ON_ACTIVITY,
				}),
			),
			NOW,
		);

		expect(read?.commentUrn).toBe(
			"urn:li:comment:(activity:7517479559219392512,7517924698068791296)",
		);
	});

	it("reads a mention in a reply to the user's comment as a reply", () => {
		const mentioned = card({
			who: "Mina Fahmi",
			what: "mentioned you in a comment.",
			texts: ["Ahmed Ghait I respect your perspective.", "The post"],
			time: "now",
			query:
				"highlightedUpdateType=MENTIONED_YOU_IN_THIS&dashCommentUrn=urn%3Ali%3Afsd_comment%3A%287517924698068791296%2Curn%3Ali%3Aactivity%3A7517479559219392512%29&dashReplyUrn=urn%3Ali%3Afsd_comment%3A%287517935479871406081%2Curn%3Ali%3Aactivity%3A7517479559219392512%29",
		});

		expect(notificationsIn(page(mentioned), NOW)).toEqual([
			{
				commentUrn: "urn:li:comment:(activity:7517479559219392512,7517924698068791296)",
				commentText: null,
				response: {
					part: "reply",
					text: "Ahmed Ghait I respect your perspective.",
					urn: "urn:li:comment:(activity:7517479559219392512,7517935479871406081)",
				},
				by: { name: "Mina Fahmi", url: "https://www.linkedin.com/in/someone" },
				madeAt: NOW,
			},
		]);
	});

	it("reckons each time LinkedIn says back from when the page was read", () => {
		const times = ["now", "12m", "7h", "2w", "3mo", "1yr"];
		const cards = times.map((time) =>
			card({
				who: "Sam",
				what: "liked your comment.",
				texts: ["A", "B"],
				time,
				query: ON_ACTIVITY,
			}),
		);

		const made = notificationsIn(page(...cards), NOW).map((one) => NOW - one.madeAt);

		expect(made).toEqual([0, 12 * 60_000, 7 * 3_600_000, 14 * DAY, 90 * DAY, 365 * DAY]);
	});

	it("tells no comment when the card shows one text alone, which may be the post", () => {
		const lone = card({
			who: "Sam",
			what: "liked your comment.",
			texts: ["The post"],
			query: ON_ACTIVITY,
		});

		expect(notificationsIn(page(lone), NOW).at(0)?.commentText).toBeNull();
	});

	it("passes over other notifications, a mention outside a reply, and a card with no time", () => {
		const posted = card({
			who: "Adie Hatem",
			what: "posted: Our dear brother…",
			texts: [],
			query:
				"highlightedUpdateUrn=urn%3Ali%3Aactivity%3A7517807963160424448&highlightedUpdateType=SHARED_BY_YOUR_NETWORK",
		});
		const mentionedInPost = card({
			who: "Sam",
			what: "mentioned you in a comment.",
			texts: ["Ahmed Ghait look"],
			query:
				"highlightedUpdateType=MENTIONED_YOU_IN_THIS&dashCommentUrn=urn%3Ali%3Afsd_comment%3A%287517924698068791296%2Curn%3Ali%3Aactivity%3A7517479559219392512%29",
		});
		const timeless = card({
			who: "Sam",
			what: "liked your comment.",
			texts: ["A", "B"],
			time: "",
			query: ON_ACTIVITY,
		});
		const views =
			'<div><a href="https://www.linkedin.com/analytics/profile-views/">Ziad Khattab viewed your profile.</a></div>';

		expect(notificationsIn(page(posted, mentionedInPost, timeless, views), NOW)).toEqual([]);
	});

	it("reads every card of the page in its order", () => {
		const read = notificationsIn(page(REPLIED, LIKED), NOW).map((one) => one.response.part);

		expect(read).toEqual(["reply", "reaction"]);
	});
});

describe("commentsOf", () => {
	it("names each comment once, in the page's order", () => {
		const other = card({
			who: "Sam",
			what: "liked your comment.",
			texts: ["A", "B"],
			query: ON_ACTIVITY,
		});
		const read = notificationsIn(page(REPLIED, other, LIKED), NOW);

		expect(commentsOf(read)).toEqual([
			COMMENT,
			"urn:li:comment:(activity:7517479559219392512,7517924698068791296)",
		]);
	});
});
