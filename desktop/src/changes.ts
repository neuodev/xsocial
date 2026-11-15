import { createContext } from "react";
import { z } from "zod";

// What a change can be about, as the native side names it with each `monitor-changed`
// (`["activities"]`, `["ideas", "issues"]`): `Topic` in packages/core/src/changes.rs, in its order.
// "everything" says anything may have changed: a sign-in, the org switched, the API reconnected.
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

// The leads' side: the leads, their companies and their tags, their activity, the proposals for
// it, what is scheduled and done on LinkedIn, and the runs collecting it.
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

// The org's content and work: ideas, posts, refs, the library, channels, the strategy, issues,
// projects and their pull requests' diffs and annotations.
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

// Every topic but "everything": what a loader skips that loads again only when anything may have
// changed (a sign-in, the org switched).
export const ALL_BUT_EVERYTHING: readonly Topic[] = TOPICS.filter(
	(topic) => topic !== "everything",
);

// The topics a change names, as `monitor-changed` carries them.
const SaidSchema = z.array(z.string());

// Whether a loader leaves a change alone: when every topic it names is one the loader doesn't
// show (`unshown`). Anything else loads again: a topic it shows, "everything", a topic it doesn't
// know (from a newer app), a change naming none, or one it can't read. So a topic missing from
// `unshown` only costs a load, never leaves a screen out of date.
//
// | said                    | unshown              | skipped |
// | ----------------------- | -------------------- | ------- |
// | ["chats"]               | ["chats", "ideas"]   | yes     |
// | ["chats", "activities"] | ["chats", "ideas"]   | no      |
// | ["everything"]          | every other topic    | no      |
// | ["zebras"]              | ["chats"]            | no      |
// | []                      | ["chats"]            | no      |
// | "chats" (not a list)    | ["chats"]            | no      |
export function skipped(payload: unknown, unshown: readonly Topic[]): boolean {
	const said = SaidSchema.safeParse(payload);
	if (!said.success || said.data.length === 0) return false;
	const ignored = new Set<string>(unshown);
	ignored.delete("everything");
	return said.data.every((topic) => ignored.has(topic));
}

// The topics the screen shown doesn't show, for every loader in it to leave alone (app.tsx sets it
// per screen; `useCommand` and `usePages` read it). None outside a screen: everything loads again.
export const UnshownContext = createContext<readonly Topic[]>([]);
