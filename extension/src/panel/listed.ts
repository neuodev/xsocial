import { type Post, safeAsync } from "@xsocial/common";
import { useCallback, useEffect, useState } from "react";

import { type Blocked, blocked, desktop } from "@/panel/connection";
import { postsIn } from "@/posts";
import { snapshot } from "@/snapshot";

// The posts the panel lists beside a page of posts, to save as refs:
//
// | state      | meaning                                              | panel shows             |
// | ---------- | ---------------------------------------------------- | ----------------------- |
// | `loading`  | reading the page, asking the app, the first time     | skeletons of posts      |
// | `ready`    | the posts read so far, in the page's order           | one card each           |
// | `failed`   | the app could not be reached, or it refused          | the reason, "Try again" |
// | `outdated` | this extension is not the app's version              | how to update it        |
export type Listed = { state: "loading" } | { state: "ready"; posts: Post[] } | Blocked;

// How often the page is read again: LinkedIn loads more posts as the user scrolls, without
// loading a page.
const REREAD_MS = 2000;

// How the page stands, above its posts:
//
//   tally(7 posts, 2 of them saved) → "7 posts on this page · 2 saved as refs"
//   tally(1 post, 1 saved)          → "1 post on this page · 1 saved as a ref"
//   tally(1 post, none saved)       → "1 post on this page · none saved yet"
export function tally(posts: Post[], saved: ReadonlySet<string>): string {
	const count = posts.filter((post) => saved.has(post.urn)).length;
	return `${postsShown(posts.length)} · ${savedAmong(count)}`;
}

function postsShown(count: number): string {
	if (count === 1) return "1 post on this page";
	return `${count} posts on this page`;
}

function savedAmong(count: number): string {
	if (count === 0) return "none saved yet";
	if (count === 1) return "1 saved as a ref";
	return `${count} saved as refs`;
}

// The posts read so far, with a new reading of the page: each kept post as the page shows it now,
// in the order first read, then the posts it shows for the first time. LinkedIn empties a post
// scrolled far out of sight, so one the page no longer shows stays as it was, and one it shows
// with less (a photo not drawn again yet) keeps what it showed before (`fresher`).
//
//   kept [A, B], read [B', C] → [A, B' (B where B' shows nothing), C]
export function gathered(kept: Post[], read: Post[]): Post[] {
	const updated = kept.map((post) => {
		const again = read.find((other) => other.urn === post.urn);
		if (again === undefined) return post;
		return fresher(post, again);
	});
	const added = read.filter((post) => !kept.some((other) => other.urn === post.urn));
	return [...updated, ...added];
}

// A post as `read` shows it, but for what it shows nothing of, which `kept` keeps, as the app
// does when a ref is saved again (models::refs' `save`):
//
//   kept { text: "Hello", media: [photo], counts: { reactions: 6 } }
//   read { text: null,    media: [],      counts: { reactions: 9 } }
//   → { text: "Hello", media: [photo], counts: { reactions: 9 } }
function fresher(kept: Post, read: Post): Post {
	return {
		...read,
		author: {
			name: read.author.name ?? kept.author.name,
			url: read.author.url ?? kept.author.url,
			pictureUrl: read.author.pictureUrl ?? kept.author.pictureUrl,
			headline: read.author.headline ?? kept.author.headline,
		},
		context: read.context ?? kept.context,
		text: read.text ?? kept.text,
		media: read.media.length > 0 ? read.media : kept.media,
		counts: {
			reactions: read.counts.reactions ?? kept.counts.reactions,
			comments: read.counts.comments ?? kept.counts.comments,
			reposts: read.counts.reposts ?? kept.counts.reposts,
		},
		posted: read.posted ?? kept.posted,
	};
}

// The page of posts in tab `tabId`: read now and every REREAD_MS after, its posts gathered as the
// user scrolls (`gathered`), and the app asked which of them are refs each time new ones show.
// Asks nothing of an app that does not work with this extension's version. `save` saves one as
// a ref and marks it saved, answering why it could not; `retry` starts over from the skeleton.
export function useListed(tabId: number) {
	const [listed, setListed] = useState<Listed>({ state: "loading" });
	// The URNs of the posts that are refs: those the app knew of, and those saved since.
	const [saved, setSaved] = useState<ReadonlySet<string>>(new Set());
	const [attempt, setAttempt] = useState(0);

	const retry = useCallback(() => {
		setListed({ state: "loading" });
		setSaved(new Set());
		setAttempt((count) => count + 1);
	}, []);

	// biome-ignore lint/correctness/useExhaustiveDependencies: `attempt` is what starts it over.
	useEffect(() => {
		let current = true;
		let timer: ReturnType<typeof setInterval> | undefined;
		let posts: Post[] = [];
		// The posts last asked about, as one key; null before the first ask.
		let asked: string | null = null;

		const read = async () => {
			const page = await snapshot(tabId);
			if (!page || !current) return;
			posts = gathered(posts, postsIn(page.html, page.takenAt, page.url));
			const shown = posts;
			const urns = shown.map((post) => post.urn);
			const key = urns.join(" ");
			if (key !== asked) {
				asked = key;
				const refs = await safeAsync(() => desktop().refsAmong(urns));
				if (!current) return;
				if (refs.errored()) return setListed({ state: "failed", error: refs.error().message });
				const known = refs.unwrap().map((ref) => ref.urn);
				setSaved((before) => new Set([...before, ...known]));
			}
			setListed({ state: "ready", posts: shown });
		};

		const start = async () => {
			const stop = await blocked();
			if (!current) return;
			if (stop) return setListed(stop);
			await read();
			if (!current) return;
			timer = setInterval(() => void read(), REREAD_MS);
		};
		void start();

		return () => {
			current = false;
			clearInterval(timer);
		};
	}, [tabId, attempt]);

	const save = useCallback(async (post: Post): Promise<string | null> => {
		const answer = await safeAsync(() => desktop().saveRef(post));
		if (answer.errored()) return answer.error().message;
		setSaved((before) => new Set([...before, post.urn]));
		return null;
	}, []);

	return { listed, saved, save, retry };
}
