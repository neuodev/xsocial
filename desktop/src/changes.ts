import { z } from "zod";

/**
 * What a change can be about, as the native side names it with each `monitor-changed`
 * (`["activities"]`, `["ideas", "issues"]`): `Topic` in packages/core/src/changes.rs, in its
 * order, each documented there. "everything" says anything may have changed: a sign-in, the org
 * switched, the API reconnected.
 */
export const TOPICS = [
	"leads",
	"companies",
	"tags",
	"activities",
	"proposals",
	"schedules",
	"engagements",
	"runs",
	"settings",
	"members",
	"strategy",
	"ideas",
	"content-tags",
	"publications",
	"refs",
	"assets",
	"channels",
	"advocates",
	"chats",
	"knowledge",
	"skills",
	"issues",
	"issue-labels",
	"projects",
	"diffs",
	"annotations",
	"update",
	"everything",
] as const;

export type Topic = (typeof TOPICS)[number];

/**
 * The leads' side: the leads, their companies and their tags, their activity, the proposals for
 * it, what is scheduled and done on LinkedIn, and the runs collecting it.
 */
export const LEAD_TOPICS: readonly Topic[] = [
	"leads",
	"companies",
	"tags",
	"activities",
	"proposals",
	"schedules",
	"engagements",
	"runs",
];

/**
 * The org's content and work: ideas, posts, refs, the library, channels, the strategy, issues,
 * projects and their pull requests' diffs and annotations.
 */
export const CONTENT_TOPICS: readonly Topic[] = [
	"ideas",
	"content-tags",
	"publications",
	"refs",
	"assets",
	"channels",
	"strategy",
	"issues",
	"issue-labels",
	"projects",
	"diffs",
	"annotations",
];

/**
 * Who is signed in and in which orgs, with whom: what the account (`api.account`) and the org's
 * directory show. Their names and pictures change with "members"; a sign-in or an org switched
 * says "everything", which every loader hears anyway.
 */
export const ACCOUNT_TOPICS: readonly Topic[] = ["members", "settings"];

/** The topics a change names, as `monitor-changed` carries them. */
const SaidSchema = z.array(z.string());

/** Every topic the window knows, to tell one from a newer app's. */
const KNOWN = new Set<string>(TOPICS);

/**
 * Whether a change concerns a loader showing `shown`: it names one of them, or "everything". A
 * change it can't read (a topic only a newer app knows, none named, not a list) concerns every
 * loader, so a screen is never left out of date; one naming only topics a loader doesn't show
 * leaves it alone. A loader names every topic its answer holds (useCommand's `topics`): one
 * missing leaves its screen stale until the next change it hears.
 *
 * | said                    | shown                 | concerns |
 * | ----------------------- | --------------------- | -------- |
 * | ["tags"]                | ["leads", "tags"]     | yes      |
 * | ["chats"]               | ["leads", "tags"]     | no       |
 * | ["chats", "tags"]       | ["leads", "tags"]     | yes      |
 * | ["everything"]          | ["members"]           | yes      |
 * | ["zebras"]              | ["chats"]             | yes      |
 * | []                      | ["chats"]             | yes      |
 * | "chats" (not a list)    | ["ideas"]             | yes      |
 */
export function concerns(payload: unknown, shown: readonly Topic[]): boolean {
	const said = SaidSchema.safeParse(payload);
	if (!said.success || said.data.length === 0) return true;
	const watched = new Set<string>(shown);
	return said.data.some(
		(topic) => topic === "everything" || !KNOWN.has(topic) || watched.has(topic),
	);
}
