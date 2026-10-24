import { Page } from "@xsocial/ui";

import { Channels } from "@/components/content/channels";
import { Ideas } from "@/components/content/ideas";
import { Refs } from "@/components/content/refs/refs";
import type { ContentPage } from "@/components/navigation";

// The Content screen: what the org posts itself (docs/content.md), its pages nested under it in
// the sidebar (navigation.ts):
//
//   Ideas     the board of what the org means to write about, filling the panel (a board view)
//   Refs      the posts, links and quotes saved to learn from for one's own
//   Channels  the accounts connected to the org's Publora, which its posts go out on
export function Content({ page }: { page: ContentPage }) {
	if (page === "ideas") return <Ideas />;
	return (
		<Page>
			<Shown page={page} />
		</Page>
	);
}

function Shown({ page }: { page: Exclude<ContentPage, "ideas"> }) {
	if (page === "refs") return <Refs />;
	return <Channels />;
}
