import { Page } from "@xsocial/ui";
import { useState } from "react";

import { Channels } from "@/components/content/channels";
import { Refs } from "@/components/content/refs";
import { Section, type Section as SectionName, SectionTabs } from "@/components/content/sections";

// The Content screen: what the org posts itself (docs/content.md), in tabs (sections.tsx),
// opening on the first:
//
//   Refs      the posts saved from LinkedIn to learn from for one's own
//   Channels  the accounts connected to the org's Publora, which its posts go out on
export function Content() {
	const [open, setOpen] = useState<SectionName>("refs");
	return (
		<Page eyebrow="What you post" title="Content">
			<SectionTabs open={open} onOpen={setOpen} />
			<Section section="refs" open={open}>
				<Refs />
			</Section>
			<Section section="channels" open={open}>
				<Channels />
			</Section>
		</Page>
	);
}
