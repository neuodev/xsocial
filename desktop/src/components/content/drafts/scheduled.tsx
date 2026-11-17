import { EmptyState, ModeButton } from "@xsocial/ui";
import { CalendarDays, List as ListIcon } from "lucide-react";
import { useState } from "react";
import { z } from "zod";
import { api } from "@/api";
import { ClockArt } from "@/components/content/art";
import { CHANNEL_TOPICS } from "@/components/content/channels";
import { Calendar } from "@/components/content/drafts/calendar";
import { loadedChannels } from "@/components/content/drafts/channels";
import { Composer, type Opening, openSaved } from "@/components/content/drafts/composer";
import { Listing } from "@/components/content/drafts/listing";
import { goesOutOf } from "@/components/content/drafts/row";
import { BarActions } from "@/components/frame";
import { useCommand } from "@/hooks/command";
import { usePages } from "@/hooks/pages";
import { useRemembered } from "@/hooks/remembered";
import { useShowing } from "@/showing";

// Content's Scheduled (docs/content.md, §4.6), as a Linear list view across the panel: what
// waits in the org's Publora to go out, soonest first, under a sticky header for each day, a
// page at a time as it scrolls (listing.tsx). A row says when it goes out; it opens on the post's
// page, which reschedules it, takes it back to a draft, or sends it now. Once out, a post leaves
// this list for Published.
//
//   Content › Scheduled
//   Today  1
//   (J)    Hiring is a team sport.  And most teams play it alone…   📎 1        6:00 PM
//   Tomorrow  2
//   (J)(J) Three things we learned shipping Xsocial                            9:00 AM
//
// It opens on the post's page in the list's place, "Scheduled" in the bar going back.
//
// It shows as a list or as a calendar (calendar.tsx), as the bar's two icons say, (☰) (🗓), the
// one shown filled, kept across launches.
export function Scheduled() {
	const [opened, setOpened] = useState<Opening | null>(null);
	// A post shown from elsewhere (its card in the agent's chat) opens on its page.
	useShowing("scheduled", (id) => setOpened(openSaved(id)));
	const [shape, setShape] = useRemembered<Shape>("scheduled-shape", ShapeSchema, "list");
	if (opened !== null) {
		return <Composer key={opened.key} opening={opened} onBack={() => setOpened(null)} />;
	}
	const open = (id: string) => setOpened(openSaved(id));
	return (
		<>
			<BarActions>
				<nav aria-label="Show as" className="flex items-center gap-1">
					<ModeButton
						label="List"
						hint="By day, soonest first"
						icon={<ListIcon aria-hidden="true" />}
						active={shape === "list"}
						onClick={() => setShape("list")}
					/>
					<ModeButton
						label="Calendar"
						hint="By week or month, dragged to another day to reschedule"
						icon={<CalendarDays aria-hidden="true" />}
						active={shape === "calendar"}
						onClick={() => setShape("calendar")}
					/>
				</nav>
			</BarActions>
			<Shown shape={shape} onOpen={open} />
		</>
	);
}

// What is scheduled shows as: a list by day, or a calendar.
type Shape = "list" | "calendar";

const ShapeSchema = z.enum(["list", "calendar"]);

function Shown({ shape, onOpen }: { shape: Shape; onOpen: (id: string) => void }) {
	if (shape === "calendar") return <Calendar onOpen={onOpen} />;
	return <List onOpen={onOpen} />;
}

function List({ onOpen }: { onOpen: (id: string) => void }) {
	const [channels] = useCommand(api.channels, "", { topics: CHANNEL_TOPICS });
	const [posts, more] = usePages((from) => api.publications("scheduled", from), "scheduled", {
		id: (post) => post.id,
		topics: ["publications", "content-tags", "ideas"],
	});
	return (
		<Listing
			posts={posts}
			more={more}
			channels={loadedChannels(channels)}
			moment={goesOutOf}
			empty={<Empty />}
			what="what is scheduled"
			onOpen={onOpen}
		/>
	);
}

// Nothing scheduled, as Linear shows an empty screen: the clock on its tile, and how something
// gets here.
//
//   ╭──╮
//   │◷ │┐
//   ╰──╯
//   Nothing scheduled
//   Schedule a draft from its page, or ask the agent to…
function Empty() {
	return (
		<EmptyState
			art={<ClockArt />}
			title="Nothing scheduled"
			text="Schedule a draft from its page, or ask the agent to, and it waits here until it goes out."
		/>
	);
}
