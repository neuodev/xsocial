import type { Activity } from "@/api";

// The post an activity is about, as LinkedIn's own page for it (`/posts/…`), never a
// `/feed/update/…` link, which opens the feed around it (and which users may block, as with
// Cold Turkey, to stay out of the feed):
//
// | activity  | opens                                                     |
// | --------- | --------------------------------------------------------- |
// | a post    | its own link, `/posts/jane-doe_hiring-activity-7348…`     |
// | a comment | the post it is on (its target), `/posts/aboutasha_phi-4`  |
// | a repost  | the original post (its target), `/posts/aboutasha_phi-4`  |
//
// A post in a LinkedIn group has only its `/feed/update/urn:li:groupPost:…` link, as LinkedIn
// gives a group post no `/posts/…` page; that one opens as it is.
export function postUrl(activity: Pick<Activity, "url" | "target">): string {
	if (activity.target === null) return activity.url;
	return activity.target.url;
}
