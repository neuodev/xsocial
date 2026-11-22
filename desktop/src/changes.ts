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
	"chats",
	"knowledge",
	"skills",
	"issues",
	"issue-labels",
	"projects",
	"diffs",
	"annotations",
	"visits",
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

/** Every topic the window knows, to tell one apart from a newer app's. */
const KNOWN_TOPICS = new Set<string>(TOPICS);

/**
 * Decides whether a change concerns a loader that shows the topics `shown`.
 *
 * - It does when the change names one of them, or "everything".
 * - It does when the change can't be read (a topic only a newer app knows, no topic named, or
 *   not a list), so a screen is never left out of date.
 * - It doesn't when the change names only topics the loader doesn't show.
 *
 * A loader names every topic its answer holds (useCommand's `topics`): one it misses leaves its
 * screen out of date until the next change it hears.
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
	const saidTopics = SaidSchema.safeParse(payload);
	if (!saidTopics.success || saidTopics.data.length === 0) return true;
	const shownTopics = new Set<string>(shown);
	return saidTopics.data.some(
		(topic) => topic === "everything" || !KNOWN_TOPICS.has(topic) || shownTopics.has(topic),
	);
}
