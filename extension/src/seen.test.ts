import { describe, expect, it } from "vitest";

import type { Captured } from "@/network";
// `plain` is the text of a comment's HTML; this file's own `plain` writes a reaction state.
import {
	commentsIn,
	othersCommentsIn,
	reactionsIn,
	repliesToMineIn,
	shownComments,
	plain as textOf,
} from "@/seen";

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

// A comment as a post's page renders it, trimmed from Downloads/www.linkedin.com-2.har: its
// block, named by its URN (the post's thread, then the comment), the author's degree (" • You"
// for the user's own), and its text.
function rendered({
	thread = "activity:7514376744083030019",
	comment,
	degree,
	text,
}: {
	thread?: string;
	comment: string;
	degree: string;
	text: string;
}) {
	return [
		`<div class="hcbk0d" componentkey="replaceableComment_urn:li:comment:(${thread},${comment})">`,
		`<p><span><span class="hcblgs">Ahmed Ghait Premium Profile You</span></span>`,
		`<span><span class="hcbk9t hcbk7r"> • ${degree}</span></span></p>`,
		`<p class="hcbiud"><span tabindex="-1" data-testid="expandable-text-box">${text}</span></p>`,
		"</div>",
	].join("");
}

const MINE = rendered({
	comment: "7514490210546499584",
	degree: "You",
	text: "Use branch protection or merge rules in GitHub: e.g., require at least one approval.",
});

const THEIRS = rendered({
	comment: "7514587167818678272",
	degree: "1st",
	text: "فيه protection rules على github",
});

describe("commentsIn", () => {
	it("reads the user's own comment on a post's page, with its URN, and no one else's", () => {
		const page = answer({ responseBody: `<main>${THEIRS}${MINE}</main>` });

		expect(commentsIn(page)).toEqual([
			{
				kind: "post",
				linkedinId: "7514376744083030019",
				made: {
					part: "comment",
					text: "Use branch protection or merge rules in GitHub: e.g., require at least one approval.",
					urn: "urn:li:comment:(activity:7514376744083030019,7514490210546499584)",
				},
			},
		]);
	});

	it("keeps its line breaks and words, without its tags and entities", () => {
		const text = 'Well said, <a href="/in/jane">Jane</a>!<br>Q&amp;A &#x1F44F;';
		const page = answer({ responseBody: rendered({ comment: "1", degree: "You", text }) });

		expect(commentsIn(page).map((seen) => seen.made)).toEqual([
			{
				part: "comment",
				text: "Well said, Jane!\nQ&A 👏",
				urn: "urn:li:comment:(activity:7514376744083030019,1)",
			},
		]);
	});

	it("reads a comment on a post named by its ugcPost, as made on that share", () => {
		const page = answer({
			responseBody: rendered({
				thread: "ugcPost:7515394705287716864",
				comment: "7515415479541428225",
				degree: "You",
				text: "Congratulations!",
			}),
		});

		expect(commentsIn(page)).toEqual([
			{
				kind: "post",
				linkedinId: "7515394705287716864",
				made: {
					part: "comment",
					text: "Congratulations!",
					urn: "urn:li:comment:(ugcPost:7515394705287716864,7515415479541428225)",
				},
			},
		]);
	});

	// As Chrome holds the page once LinkedIn's scripts have rendered it (a page saved from it,
	// Downloads/Ahmed Ghait _ LinkedIn.html): the mark's leading space in a span of its own, and
	// a long text's "… more" button within its box.
	it("reads the user's comment as the page holds it once rendered", () => {
		const more = '<button type="button"><span><span>…</span><span> more</span></span></button>';
		const page = answer({
			responseBody: rendered({ comment: "1", degree: "You", text: `A long one${more}` }).replace(
				'<span class="hcbk9t hcbk7r"> • You</span>',
				'<span class="gflkzv gfllgi"> </span>• You</span>',
			),
		});

		expect(commentsIn(page).map((seen) => seen.made)).toEqual([
			{
				part: "comment",
				text: "A long one",
				urn: "urn:li:comment:(activity:7514376744083030019,1)",
			},
		]);
	});

	it("reads a comment the page renders twice once", () => {
		const page = answer({ responseBody: `${MINE}${MINE}` });

		expect(commentsIn(page)).toHaveLength(1);
	});

	it("reads nothing but a page: not a request's answer, nor another site's", () => {
		expect(commentsIn(answer({ kind: "request", responseBody: MINE }))).toEqual([]);
		expect(commentsIn(answer({ url: "https://evil.example/posts/x", responseBody: MINE }))).toEqual(
			[],
		);
		expect(commentsIn(answer({ responseBody: null }))).toEqual([]);
	});
});

describe("shownComments", () => {
	it("counts every comment a page shows, the user's and others', and nothing but a page", () => {
		expect(shownComments(answer({ responseBody: `${THEIRS}${MINE}` }))).toBe(2);
		expect(shownComments(answer({ responseBody: "<main></main>" }))).toBe(0);
		expect(shownComments(answer({ kind: "request", responseBody: MINE }))).toBeNull();
	});
});

describe("plain", () => {
	it("decodes the entities LinkedIn writes, and leaves one it does not know", () => {
		expect(textOf("&lt;b&gt; &quot;hi&quot; &apos;x&apos;&nbsp;&#128079; &bogus;")).toBe(
			"<b> \"hi\" 'x' 👏 &bogus;",
		);
	});
});

// The user's comment on Mina Fahmi's post and her reply to it, as her post's page renders them,
// trimmed from tmp/full-post-with-a-full-reply.txt: their classes, keys, pictures and buttons'
// icons left out, the rest as it is. The reply's block sits beside the comment's, not in it.
const COMMENTED = `<div><div><div componentkey="replaceableComment_urn:li:comment:(activity:7517479559219392512,7517924698068791296)"><div><div><a href="https://www.linkedin.com/in/neuodev/"><figure></figure></a></div><div><a href="https://www.linkedin.com/in/neuodev/"><div><p><span><span>Ahmed Ghait Premium Profile You</span><span>Ahmed Ghait<span> </span><span></span><span><span> • You</span></span></span></span></p></div><div><p><span>I build the durable systems AI runs on —&nbsp;Systems Architect at Aguru AI</span></p></div></a><div><p><span>1h</span></p></div><button type="button" aria-label="View more options for Ahmed Ghait’s comment."><span></span></button></div><div><p><span data-testid="expandable-text-box">Respect the intent ya Mina, but I see the rope differently.</span></p></div></div></div></div></div>`;

const REPLY = `<div><div><div componentkey="replaceableComment_urn:li:comment:(activity:7517479559219392512,7517935479871406081)"><div><div componentkey="CommentComponentReference_urn:li:comment:(activity:7517479559219392512,7517935479871406081)"><div><a href="https://www.linkedin.com/in/mina-fahmi98/"><div><p><span>Mina Fahmi</span></p></div><p>Author</p></a><div><p><span>59m</span></p></div><button type="button" aria-label="View more options for Mina Fahmi’s comment."><span></span></button></div><div><p componentkey="eaf92151"><span data-testid="expandable-text-box"><span><a aria-label="View Ahmed Ghait’s profile" href="https://www.linkedin.com/in/neuodev/"><strong><span><strong>Ahmed Ghait</strong></span></strong></a></span><br>I respect your perspective, and I can see your point.<br><br>You're right that the employer holds more organizational power.<button type="button" data-testid="expandable-text-button"><span><span><span>…</span><span> more</span></span></span></button></span></p></div></div></div></div></div></div>`;

describe("othersCommentsIn", () => {
	it("reads others' comments on a post's page whole, with their lines, and not the user's", () => {
		const page = answer({ responseBody: `<main>${MINE}${REPLY}${THEIRS}</main>` });

		expect(othersCommentsIn(page)).toEqual([
			{
				urn: "urn:li:comment:(activity:7517479559219392512,7517935479871406081)",
				text: "Ahmed Ghait\nI respect your perspective, and I can see your point.\n\nYou're right that the employer holds more organizational power.",
			},
			{
				urn: "urn:li:comment:(activity:7514376744083030019,7514587167818678272)",
				text: "فيه protection rules على github",
			},
		]);
	});

	it("reads a comment rendered twice once, and nothing from a request's answer", () => {
		const page = answer({ responseBody: `${REPLY}${REPLY}` });
		const request = answer({ kind: "request", responseBody: REPLY });

		expect(othersCommentsIn(page)).toHaveLength(1);
		expect(othersCommentsIn(request)).toEqual([]);
	});
});

describe("repliesToMineIn", () => {
	// When the page was read.
	const READ_AT = 1_791_000_000_000;

	it("reads a reply that opens with a mention of the user as a reply to their comment above it", () => {
		const page = answer({
			responseBody: `<main>${COMMENTED}${REPLY}</main>`,
			finishedAt: READ_AT,
		});

		expect(repliesToMineIn(page)).toEqual([
			{
				commentUrn: "urn:li:comment:(activity:7517479559219392512,7517924698068791296)",
				commentText: "Respect the intent ya Mina, but I see the rope differently.",
				response: {
					part: "reply",
					text: "Ahmed Ghait\nI respect your perspective, and I can see your point.\n\nYou're right that the employer holds more organizational power.",
					urn: "urn:li:comment:(activity:7517479559219392512,7517935479871406081)",
				},
				by: { name: "Mina Fahmi", url: "https://www.linkedin.com/in/mina-fahmi98" },
				madeAt: READ_AT - 59 * 60_000,
			},
		]);
	});

	it("reads no reply before the user's comment, none without the mention, and each once", () => {
		const unmentioned = REPLY.replace("/in/neuodev/", "/in/someone-else/");

		expect(repliesToMineIn(answer({ responseBody: `${REPLY}${COMMENTED}` }))).toEqual([]);
		expect(repliesToMineIn(answer({ responseBody: `${COMMENTED}${unmentioned}` }))).toEqual([]);
		expect(repliesToMineIn(answer({ responseBody: `${COMMENTED}${THEIRS}` }))).toEqual([]);
		expect(
			repliesToMineIn(answer({ responseBody: `${COMMENTED}${REPLY}${COMMENTED}${REPLY}` })),
		).toHaveLength(1);
	});
});
