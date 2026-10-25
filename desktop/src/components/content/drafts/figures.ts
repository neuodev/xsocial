import type { Metrics, PostMetrics } from "@/api";

// What a row shows of how a publication did: its posts' impressions, reactions and comments
// added up, each over the posts that count it; null where none does.
//
// | posts                                                       | totals                        |
// | ----------------------------------------------------------- | ----------------------------- |
// | LinkedIn 1,200 impressions, 36 reactions, no comments count; | 1,200 impressions,            |
// | Bluesky no impressions, 42 reactions, 3 comments            | 78 reactions, 3 comments      |
// | X, unreported                                               | none of the three             |
export type Totals = Pick<Metrics, "impressions" | "reactions" | "comments">;

export function totalsOf(posts: PostMetrics[]): Totals {
	return {
		impressions: sumOf(posts, "impressions"),
		reactions: sumOf(posts, "reactions"),
		comments: sumOf(posts, "comments"),
	};
}

// One figure added up over the posts that count it; null when none does.
function sumOf(posts: PostMetrics[], figure: keyof Totals): number | null {
	const counted = posts.flatMap((post) => countOf(post, figure));
	if (counted.length === 0) return null;
	return counted.reduce((sum, value) => sum + value, 0);
}

// A post's figure, as a list of one to add; none where it has no metrics, or doesn't count it.
function countOf(post: PostMetrics, figure: keyof Totals): number[] {
	if (post.metrics === null) return [];
	const value = post.metrics[figure];
	if (value === null) return [];
	return [value];
}

// Each figure a post counts, in words, in the order people read them, its thousands grouped;
// none for one it doesn't count.
//
//   impressions 1240, reach 800, reactions 36, comments 1, the rest none →
//   ["1,240 impressions", "800 reached", "36 reactions", "1 comment"]
const WORDS: [keyof Metrics, string, string][] = [
	["impressions", "impression", "impressions"],
	["reach", "reached", "reached"],
	["reactions", "reaction", "reactions"],
	["comments", "comment", "comments"],
	["reposts", "repost", "reposts"],
	["quotes", "quote", "quotes"],
	["saves", "save", "saves"],
];

const grouped = new Intl.NumberFormat();

// A channel's followers in words: "1 follower", "1,234 followers".
export function followersOf(followers: number): string {
	return `${grouped.format(followers)} ${followers === 1 ? "follower" : "followers"}`;
}

export function wordsOf(metrics: Metrics): string[] {
	return WORDS.flatMap(([figure, one, many]) => {
		const value = metrics[figure];
		if (value === null) return [];
		return [`${grouped.format(value)} ${value === 1 ? one : many}`];
	});
}

// Why a post has no figures, in a line for its channel on the post's page, its platform named
// as its users know it (`platform`: "X"):
//
// | unmeasured    | says                                           |
// | ------------- | ---------------------------------------------- |
// | `not-out`     | Not out yet                                    |
// | `unreported`  | Publora reports no figures for X               |
// | `unavailable` | No figures just now                            |
// | `plan`        | Your Publora plan has no analytics             |
// | none          | (it has figures: null)                         |
export function reasonOf(post: PostMetrics, platform: string): string | null {
	if (post.unmeasured === "not-out") return "Not out yet";
	if (post.unmeasured === "unreported") return `Publora reports no figures for ${platform}`;
	if (post.unmeasured === "unavailable") return "No figures just now";
	if (post.unmeasured === "plan") return "Your Publora plan has no analytics";
	return null;
}
