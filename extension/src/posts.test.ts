// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";

import { postsIn } from "@/posts";

// When the page was read, and the page.
const NOW = 1_792_300_000_000;
const DAY = 24 * 60 * 60 * 1000;
const PAGE = "https://www.linkedin.com/company/recruitera-ai/posts/";

// Posts as a company's posts page renders them, trimmed from tmp/company-posts-1.txt: the hashed
// classes, ids, icons and buttons left out, the rest as it is. Each part is written only when
// given, as a post shows only the parts it has.
type Parts = {
	urn: string;
	header?: string;
	actor?: string;
	text?: string;
	content?: string;
	counts?: string;
};

function article({ urn, header = "", actor = RECRUITERA, text, content = "", counts = "" }: Parts) {
	const words =
		text === undefined
			? ""
			: `<div class="update-components-text relative" dir="ltr"><span class="break-words"><span dir="ltr">${text}</span></span></div>`;
	return `<div class="feed-shared-update-v2 artdeco-card" role="article" data-urn="${urn}"><h2 class="visually-hidden">Feed post</h2>${header}${actor}${words}${content}<div class="social-details-social-counts"><ul>${counts}</ul></div></div>`;
}

function actor({
	href,
	picture,
	name,
	degree = "",
	description,
	when,
}: {
	href: string;
	picture: string;
	name: string;
	degree?: string;
	description: string;
	when: string;
}): string {
	return `<div class="update-components-actor__container"><a class="update-components-actor__image" href="${href}"><img src="${picture}" class="EntityPhoto-square-3 update-components-actor__avatar-image"></a><div class="update-components-actor__meta"><a class="update-components-actor__meta-link" href="${href}"><span class="update-components-actor__title"><span class="hoverable-link-text t-14"><span dir="ltr"><span><span>${name}</span></span></span></span>${degree}</span><span class="update-components-actor__description"><span>${description}</span></span></a><span class="update-components-actor__sub-description"><span>${when} •<span class="white-space-pre"> </span><span><li-icon type="globe-americas"></li-icon></span></span></span></div></div>`;
}

const RECRUITERA = actor({
	href: "https://www.linkedin.com/company/recruitera-ai/posts",
	picture: "https://media.licdn.com/dms/image/v2/logo",
	name: "Recruitera",
	description: "5,818 followers",
	when: "2d",
});

const HUDA = actor({
	href: "https://www.linkedin.com/in/huda-elshwadfy-a4094a24a?miniProfileUrn=urn%3Ali%3Afsd_profile%3AACoAAD2",
	picture: "https://media.licdn.com/dms/image/v2/huda",
	name: "Huda Elshwadfy",
	degree: "<span><span><span> </span><svg></svg><span> </span>• 2nd</span></span>",
	description: "Product Marketing Manager at Recruitera | GTM &amp; Growth",
	when: "1w",
});

const REPOSTED =
	'<div class="update-components-header"><div class="update-components-header__text-wrapper"><span class="update-components-header__text-view"><span><a href="https://www.linkedin.com/company/recruitera-ai/">Recruitera</a></span><span class="white-space-pre"> </span>reposted this</span></div></div>';

function image(url: string, alt: string): string {
	return `<div class="update-components-image update-components-image--single-image"><button class="update-components-image__image-link"><span class="visually-hidden">Activate to view larger image,</span><img src="${url}" alt="${alt}" class="update-components-image__image evi-image"></button></div>`;
}

const VIDEO =
	'<div class="update-components-linkedin-video"><div class="update-components-linkedin-video__container"><div class="vjs-poster-background"></div><video class="vjs-tech" poster="https://media.licdn.com/dms/image/v2/videocover-low/0/1792316308926" src="blob:https://www.linkedin.com/24edbd60"></video></div></div>';

const DOCUMENT =
	'<div class="update-components-document__container"><div class="document-s-container"><iframe title="Document player for: Swipe to see the new Recruitera."></iframe></div></div>';

function count(label: string, reactions = false): string {
	const marked = reactions ? " data-reaction-details" : "";
	return `<li><button${marked} aria-label="${label}" type="button"><span aria-hidden="true">${label}</span></button></li>`;
}

function page(...articles: string[]): string {
	return `<html><body><main><div class="scaffold-finite-scroll__content">${articles.map((one) => `<div class="occludable-update">${one}</div>`).join("")}</div></main></body></html>`;
}

describe("postsIn", () => {
	it("reads a company's post: author, words with their lines, photo, counts and about when", () => {
		const html = page(
			article({
				urn: "urn:li:activity:7517177661505503232",
				text: 'So, have you checked us out yet? 👀<span><br></span><span><br></span>Your recruitment hub is just a click away.<span><br></span><a href="https://recruitera.ai/">https://recruitera.ai/</a>',
				content: image(
					"https://media.licdn.com/dms/image/v2/feedshare-shrink_800/0/1792071206994",
					"graphical user interface, application",
				),
				counts: count("6 reactions", true) + count("1 repost of Recruitera’s post"),
			}),
		);

		expect(postsIn(html, NOW, PAGE)).toEqual([
			{
				urn: "urn:li:activity:7517177661505503232",
				url: "https://www.linkedin.com/feed/update/urn:li:activity:7517177661505503232/",
				author: {
					name: "Recruitera",
					url: "https://www.linkedin.com/company/recruitera-ai",
					pictureUrl: "https://media.licdn.com/dms/image/v2/logo",
					headline: "5,818 followers",
				},
				context: null,
				text: "So, have you checked us out yet? 👀\n\nYour recruitment hub is just a click away.\nhttps://recruitera.ai/",
				media: [
					{
						kind: "image",
						url: "https://media.licdn.com/dms/image/v2/feedshare-shrink_800/0/1792071206994",
						alt: "graphical user interface, application",
					},
				],
				counts: { reactions: 6, comments: null, reposts: 1 },
				posted: { at: NOW - 2 * DAY, precision: DAY },
				pageUrl: PAGE,
			},
		]);
	});

	it("reads a person's post the company reposted, without their degree or the link's tracking", () => {
		const html = page(
			article({
				urn: "urn:li:activity:7513544673588695040",
				header: REPOSTED,
				actor: HUDA,
				text: 'That’s what the team tries to do in<span class="white-space-pre"> </span><a href="https://www.linkedin.com/company/recruitera-ai/"><span><span>Recruitera</span></span></a><span><br></span><a href="https://www.linkedin.com/search/results/all/?keywords=%23productmarketing"><span class="visually-hidden">hashtag</span>#productmarketing</a>',
				counts:
					count("26 reactions", true) +
					count("2 comments on Huda Elshwadfy’s post") +
					count("2 reposts of Huda Elshwadfy’s post"),
			}),
		);

		const [post] = postsIn(html, NOW, PAGE);

		expect(post?.author).toEqual({
			name: "Huda Elshwadfy",
			url: "https://www.linkedin.com/in/huda-elshwadfy-a4094a24a",
			pictureUrl: "https://media.licdn.com/dms/image/v2/huda",
			headline: "Product Marketing Manager at Recruitera | GTM & Growth",
		});
		expect(post?.context).toBe("Recruitera reposted this");
		expect(post?.text).toBe("That’s what the team tries to do in Recruitera\n#productmarketing");
		expect(post?.counts).toEqual({ reactions: 26, comments: 2, reposts: 2 });
		expect(post?.posted).toEqual({ at: NOW - 7 * DAY, precision: 7 * DAY });
	});

	it("reads a video by its cover and a document by its title", () => {
		const html = page(
			article({ urn: "urn:li:activity:1", text: "كبرنا الـ R", content: VIDEO }),
			article({ urn: "urn:li:activity:2", text: "You noticed the new look.", content: DOCUMENT }),
		);

		expect(postsIn(html, NOW, PAGE).map((post) => post.media)).toEqual([
			[
				{
					kind: "video",
					coverUrl: "https://media.licdn.com/dms/image/v2/videocover-low/0/1792316308926",
				},
			],
			[{ kind: "document", title: "Swipe to see the new Recruitera." }],
		]);
	});

	// | the reactions' button says     | reactions |
	// | ------------------------------ | --------- |
	// | "Mohamed Khattab and 13 others" | 14        |
	// | "Mohamed Khattab and 1 other"  | 2         |
	// | "Mohamed Khattab"              | 1         |
	// | "1,204 reactions"              | 1204      |
	// | no button                      | null      |
	it("counts the reactions a known name stands in for", () => {
		const reacted = (label: string | null, urn: string) =>
			article({
				urn,
				text: "Hello",
				counts: label === null ? "" : count(label, true),
			});
		const html = page(
			reacted("Mohamed Khattab and 13 others", "urn:li:activity:1"),
			reacted("Mohamed Khattab and 1 other", "urn:li:activity:2"),
			reacted("Mohamed Khattab", "urn:li:activity:3"),
			reacted("1,204 reactions", "urn:li:activity:4"),
			reacted(null, "urn:li:activity:5"),
		);

		expect(postsIn(html, NOW, PAGE).map((post) => post.counts.reactions)).toEqual([
			14,
			2,
			1,
			1204,
			null,
		]);
	});

	it("passes over an ad, a post emptied out of sight, and a post rendered twice", () => {
		const post = article({ urn: "urn:li:activity:7", text: "Explore Recruitera today!" });
		const html = page(
			article({ urn: "urn:li:inAppPromotion:16342", text: "Try Premium" }),
			post,
			article({ urn: "urn:li:activity:8", actor: "" }),
			post,
		);

		expect(postsIn(html, NOW, PAGE).map((one) => one.urn)).toEqual(["urn:li:activity:7"]);
	});

	it("leaves out what the page has not drawn yet: a photo without an address, an unknown time", () => {
		const html = page(
			article({
				urn: "urn:li:activity:9",
				actor: actor({
					href: "/in/jane-doe/",
					picture: "data:image/gif;base64,R0lGOD",
					name: "Jane Doe",
					description: "Recruiter",
					when: "Promoted",
				}),
				content: image("", "a photo"),
			}),
		);

		const [post] = postsIn(html, NOW, PAGE);

		expect(post?.author.url).toBe("https://www.linkedin.com/in/jane-doe");
		expect(post?.author.pictureUrl).toBeNull();
		expect(post?.text).toBeNull();
		expect(post?.media).toEqual([]);
		expect(post?.posted).toBeNull();
	});
});
