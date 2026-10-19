import type { Post, RefMedia } from "@xsocial/common";

import { ago, precisionOf } from "@/ago";
import { leadUrl } from "@/linkedin";

// The posts a LinkedIn page lists, read from the page as rendered, so the panel shows them beside
// it to save as refs (panel/posts.tsx). Seen on a company's posts page
// (tmp/company-posts-1.txt), which LinkedIn draws with its classic feed's markup: each post is an
// article named by its URN, its parts marked by stable `update-components-*` classes (the hashed
// ones beside them change with each release, so nothing here relies on those):
//
//   <div role="article" data-urn="urn:li:activity:7517177661505503232">
//     <div class="update-components-header">            "Recruitera reposted this" (some)
//     <div class="update-components-actor__container">  picture, name, headline, "2d •"
//     <div class="update-components-text">               its words, lines as <br>
//     <div class="update-components-image">              photos (or -linkedin-video, -document)
//     <div class="social-details-social-counts">         "6 reactions", "1 repost of …"
//   </div>
//
// LinkedIn renders a post's whole text and only clamps it on screen, so it is read whole, without
// pressing "…more". An ad (`urn:li:inAppPromotion:16342`) is no post and is passed over, as is a
// post LinkedIn has emptied while it is scrolled far out of sight (it says nothing of itself).

// The URN of a post, by its activity or its share.
const POST_URN = /^urn:li:(?:activity|ugcPost|share):\d+$/;

// A count under a post, as its button is labelled: "6 reactions", "2 comments on Recruitera’s
// post", "1 repost of Recruitera’s post", "1,204 reactions".
const COUNT = /^([\d,]+) (reaction|comment|repost)s?\b/;

// When it was posted, first under the author's name: "2d •", "1w • Edited •".
const WHEN = /^(\S+)\s*•/;

// The document player's title, before the document's own: "Document player for: Swipe".
const DOCUMENT = /^Document player for:\s*/;

// Every post the page lists, in its order, each once, its time reckoned back from `now`, when
// the page was read, and `pageUrl`, the page it is on.
//
//   postsIn(<Recruitera's post of an image, "2d •", 6 reactions, 1 repost>, now, page)
//   → [{ urn: "urn:li:activity:7517177661505503232",
//        url: "https://www.linkedin.com/feed/update/urn:li:activity:7517177661505503232/",
//        author: { name: "Recruitera", url: "https://www.linkedin.com/company/recruitera-ai",
//                  pictureUrl: "https://media.licdn.com/…", headline: "5,818 followers" },
//        context: null, text: "So, have you checked us out yet? 👀\n\n…",
//        media: [{ kind: "image", url: "https://media.licdn.com/…", alt: "graphical user interface" }],
//        counts: { reactions: 6, comments: null, reposts: 1 },
//        posted: { at: now - 2 days, precision: 1 day }, pageUrl: page }]
//   postsIn(<an ad, a post emptied out of sight>, now, page) → []
export function postsIn(html: string, now: number, pageUrl: string): Post[] {
	const page = new DOMParser().parseFromString(html, "text/html");
	const posts = [...page.querySelectorAll('[role="article"][data-urn]')].flatMap((article) => {
		const post = readPost(article, now, pageUrl);
		if (post === null) return [];
		return [post];
	});
	return posts.filter(
		(post, index) => posts.findIndex((other) => other.urn === post.urn) === index,
	);
}

// The post an article shows; null for one that is no post (an ad) or says nothing of itself.
function readPost(article: Element, now: number, pageUrl: string): Post | null {
	const urn = article.getAttribute("data-urn");
	if (urn === null || !POST_URN.test(urn)) return null;
	const author = authorOf(article);
	const text = textOf(article.querySelector(".update-components-text"));
	if (author.name === null && text === null) return null;
	return {
		urn,
		url: `https://www.linkedin.com/feed/update/${urn}/`,
		author,
		context: words(article.querySelector(".update-components-header__text-view")),
		text,
		media: mediaOf(article),
		counts: countsOf(article),
		posted: postedOf(article, now),
		pageUrl,
	};
}

// Who wrote the post, from the block above it. Their name is the title's text in its own
// direction, without the degree or "Verified" beside it; the line under it is a person's headline
// or a company's followers.
//
//   <span class="update-components-actor__title"><span dir="ltr"><span>Huda Elshwadfy</span></span>
//     <span> • 2nd</span></span>                                      → name "Huda Elshwadfy"
function authorOf(article: Element): Post["author"] {
	const title = article.querySelector(".update-components-actor__title");
	const link = article.querySelector("a.update-components-actor__meta-link");
	const picture = article.querySelector("img.update-components-actor__avatar-image");
	return {
		name: words(title?.querySelector('[dir="ltr"]') ?? title),
		url: pageOf(filled(link?.getAttribute("href"))),
		pictureUrl: imageUrl(picture),
		headline: words(article.querySelector(".update-components-actor__description")),
	};
}

// The author's page, without what LinkedIn adds to the link: a person's profile in the app's form
// (leadUrl), a company's page without its tab; null for no link.
//
//   "https://www.linkedin.com/in/huda-elshwadfy-a4094a24a?miniProfileUrn=urn%3A…"
//       → "https://www.linkedin.com/in/huda-elshwadfy-a4094a24a"
//   "https://www.linkedin.com/company/recruitera-ai/posts" → "https://www.linkedin.com/company/recruitera-ai"
//   "https://www.linkedin.com/school/aast/"                → "https://www.linkedin.com/school/aast/"
function pageOf(href: string | null): string | null {
	// "https://www.linkedin.com" resolves a link the page writes from its root ("/in/jane").
	if (href === null || !URL.canParse(href, "https://www.linkedin.com")) return null;
	const { origin, pathname } = new URL(href, "https://www.linkedin.com");
	const person = leadUrl(`${origin}${pathname}`);
	if (person !== null) return person;
	const company = pathname.match(/^\/company\/[^/]+/)?.at(0);
	if (company !== undefined) return `${origin}${company}`;
	return `${origin}${pathname}`;
}

// The photos, a video's cover and a document's title, in the order the post shows them. A photo
// not loaded yet (no address) is left out; a video not drawn yet has no cover.
function mediaOf(article: Element): RefMedia[] {
	const images = [...article.querySelectorAll("img.update-components-image__image")].flatMap(
		(image): RefMedia[] => {
			const url = imageUrl(image);
			if (url === null) return [];
			return [{ kind: "image", url, alt: filled(image.getAttribute("alt")) }];
		},
	);
	const videos = [...article.querySelectorAll(".update-components-linkedin-video")].map(
		(video): RefMedia => ({
			kind: "video",
			coverUrl: filled(video.querySelector("video")?.getAttribute("poster")),
		}),
	);
	const documents = [...article.querySelectorAll(".update-components-document__container")].map(
		(document): RefMedia => ({ kind: "document", title: documentTitle(document) }),
	);
	return [...images, ...videos, ...documents];
}

// "Document player for: Swipe" → "Swipe"; null when the player has no title.
function documentTitle(document: Element): string | null {
	const title = filled(document.querySelector("iframe[title]")?.getAttribute("title"));
	if (title === null) return null;
	return filled(title.replace(DOCUMENT, ""));
}

// An image's address, when it has loaded one from LinkedIn's servers.
function imageUrl(image: Element | null | undefined): string | null {
	const src = image?.getAttribute("src");
	if (!src?.startsWith("https://")) return null;
	return src;
}

// The counts under the post, each null when it shows none (LinkedIn hides a zero).
//
//   "6 reactions", "1 repost of Recruitera’s post" → { reactions: 6, comments: null, reposts: 1 }
function countsOf(article: Element): Post["counts"] {
	const counts = new Map(
		[...article.querySelectorAll(".social-details-social-counts [aria-label]")].flatMap(
			(counted): [string, number][] => {
				const [, value, of] = filled(counted.getAttribute("aria-label"))?.match(COUNT) ?? [];
				if (value === undefined || of === undefined) return [];
				return [[of, number(value)]];
			},
		),
	);
	const reacted = article.querySelector(
		".social-details-social-counts [data-reaction-details][aria-label]",
	);
	return {
		reactions: reactionsOf(filled(reacted?.getAttribute("aria-label"))),
		comments: counts.get("comment") ?? null,
		reposts: counts.get("repost") ?? null,
	};
}

// How many reacted, as the reactions' button is labelled: a count, or, when someone the user
// knows reacted, their name and how many others, or their name alone.
//
//   "6 reactions"                    → 6
//   "Mohamed Khattab and 13 others"  → 14
//   "Mohamed Khattab and 1 other"    → 2
//   "Mohamed Khattab"                → 1
//   null (no button: no reactions)   → null
function reactionsOf(label: string | null): number | null {
	if (label === null) return null;
	const [, value, of] = label.match(COUNT) ?? [];
	if (value !== undefined && of === "reaction") return number(value);
	const others = label.match(/ and ([\d,]+) others?$/)?.at(1);
	if (others !== undefined) return number(others) + 1;
	return 1;
}

// "1,204" → 1204
function number(digits: string): number {
	return Number(digits.replaceAll(",", ""));
}

// About when the post was posted, as precise as the page says it: "2d •" read at `now` is two
// days before, to the day. Null when it says no time LinkedIn's way.
function postedOf(article: Element, now: number): Post["posted"] {
	const said = words(article.querySelector(".update-components-actor__sub-description"));
	const when = said?.match(WHEN)?.at(1);
	if (when === undefined) return null;
	const before = ago(when);
	const precision = precisionOf(when);
	if (before === null || precision === null) return null;
	return { at: now - before, precision };
}

// The post's words as the page lays them out: each <br> a line, runs of spaces one space, words
// LinkedIn hides from the eye (the "hashtag" a screen reader says before "#hiring") left out.
// Null for a post without words.
//
//   "Explore Recruitera today!<br><a><span class="visually-hidden">hashtag</span>#hiring</a>"
//   → "Explore Recruitera today!\n#hiring"
function textOf(element: Element | null): string | null {
	if (element === null) return null;
	const text = laidOut(element)
		.split("\n")
		.map((line) => line.trim())
		.join("\n")
		.replace(/\n{3,}/g, "\n\n")
		.trim();
	if (text === "") return null;
	return text;
}

function laidOut(node: Node): string {
	if (node instanceof Text) return node.data.replace(/\s+/g, " ");
	if (node.nodeName === "BR") return "\n";
	if (node instanceof Element && node.classList.contains("visually-hidden")) return "";
	return [...node.childNodes].map(laidOut).join("");
}

// An element's text as it reads on one line; null for none, or no element.
//
//   <span> Huda   Elshwadfy </span> → "Huda Elshwadfy"
function words(element: Element | null | undefined): string | null {
	return filled(element?.textContent?.replace(/\s+/g, " "));
}

// A value trimmed; null when there is none, or nothing but spaces.
//
//   " Swipe " → "Swipe"      "  " → null      undefined → null
function filled(value: string | null | undefined): string | null {
	const trimmed = value?.trim();
	if (trimmed === undefined || trimmed === "") return null;
	return trimmed;
}
