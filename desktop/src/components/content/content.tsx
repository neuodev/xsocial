import type { OrgId } from "@xsocial/common";

import { Assets } from "@/components/content/assets/assets";
import { Channels } from "@/components/content/channels";
import { Drafts } from "@/components/content/drafts/drafts";
import { Published } from "@/components/content/drafts/published";
import { Scheduled } from "@/components/content/drafts/scheduled";
import { Ideas } from "@/components/content/ideas";
import { Insights } from "@/components/content/insights/insights";
import { Refs } from "@/components/content/refs/refs";
import { StrategyPage } from "@/components/content/strategy/strategy";
import type { ContentPage } from "@/components/navigation";

// The Content screen: what the org posts itself (docs/content.md), its pages nested under it in
// the sidebar (navigation.ts):
//
//   Ideas     the board of what the org means to write about, filling the panel (a board view)
//   Drafts    its posts being written, drafts in its Publora, a list across the panel, each
//             written on a page of its own
//   Scheduled what waits to go out, soonest first, by day, each opening on its page
//   Published what went out, the latest first, by day, with how each did
//   Insights  what the last 30 or 90 days of it say: by week, best times, what works, top posts
//   Refs      the posts, links, quotes and images saved to learn from for one's own, a list
//             across the panel (a list view)
//   Assets    the org's library of images, videos and files, to look through, tag and clean
//             up, a list across the panel
//   Channels  the accounts connected to the org's Publora, which its posts go out on, a list
//             across the panel, by platform
//   Strategy  the org's strategy and the user's own, everything is written to, a column of cards
//
// `org` is the org this device works in (null while it is unknown), whose members own channels.
export function Content({ page, org }: { page: ContentPage; org: OrgId | null }) {
	if (page === "ideas") return <Ideas />;
	if (page === "drafts") return <Drafts />;
	if (page === "scheduled") return <Scheduled />;
	if (page === "published") return <Published />;
	if (page === "insights") return <Insights />;
	if (page === "refs") return <Refs />;
	if (page === "assets") return <Assets />;
	if (page === "strategy") return <StrategyPage />;
	return <Channels org={org} />;
}
