import { EmptyState } from "@xsocial/ui";
import { useState } from "react";
import { api } from "@/api";
import { TileArt } from "@/components/content/art";
import { CHANNEL_TOPICS } from "@/components/content/channels";
import { loadedChannels } from "@/components/content/drafts/channels";
import { Composer, type Opening, openSaved } from "@/components/content/drafts/composer";
import { Listing } from "@/components/content/drafts/listing";
import { RowFigures } from "@/components/content/drafts/results";
import { wentOutOf } from "@/components/content/drafts/row";
import { useCommand } from "@/hooks/command";
import { usePages } from "@/hooks/pages";
import { useShowing } from "@/showing";

// Content's Published (docs/content.md, §4.6), as a Linear list view across the panel: what went
// out of the org's Publora, the latest out first, under a sticky header for each day, a page at
// a time as it scrolls (listing.tsx). A row says how it did, its posts' figures together, read
// from Publora as it shows (results.tsx), and when it went out; it opens on the post's page,
// where each channel's figures and the post's link are.
//
//   Content › Published
//   Today  1
//   (J)    Hiring is a team sport.  And most teams play it alone…   👁 1.2K ♡ 78 💬 3   9:00 AM
//   Yesterday  1
//   (J)(J) Three things we learned shipping Xsocial                 ♡ 12                6:00 PM
//
// It opens on the post's page in the list's place, "Published" in the bar going back.
export function Published() {
	const [opened, setOpened] = useState<Opening | null>(null);
	// A post shown from elsewhere (its card in the agent's chat) opens on its page.
	useShowing("published", (id) => setOpened(openSaved(id)));
	const [channels] = useCommand(api.channels, "", { topics: CHANNEL_TOPICS });
	const [posts, more] = usePages((from) => api.publications("published", from), "published", {
		id: (post) => post.id,
		topics: ["publications", "content-tags", "ideas"],
	});
	if (opened !== null) {
		return <Composer key={opened.key} opening={opened} onBack={() => setOpened(null)} />;
	}
	return (
		<Listing
			posts={posts}
			more={more}
			channels={loadedChannels(channels)}
			moment={wentOutOf}
			figures={(post) => <RowFigures id={post.id} />}
			empty={<Empty />}
			what="what went out"
			onOpen={(id) => setOpened(openSaved(id))}
		/>
	);
}

// Nothing out yet, as Linear shows an empty screen: the channels' tile, and how something gets
// here.
//
//   ╭──╮
//   │◉ │┐
//   ╰──╯
//   Nothing published yet
//   Posts show here once they go out, with how each did…
function Empty() {
	return (
		<EmptyState
			art={<TileArt />}
			title="Nothing published yet"
			text="Posts show here once they go out, with how each did on its channels."
		/>
	);
}
