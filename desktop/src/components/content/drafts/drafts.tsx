import { Button, EmptyState, More, Skeleton } from "@xsocial/ui";
import { Plus } from "lucide-react";
import { useState } from "react";
import { api, type Channel, type Listed } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { CHANNEL_TOPICS } from "@/components/content/channels";
import { CardsArt } from "@/components/content/drafts/art";
import { loadedChannels } from "@/components/content/drafts/channels";
import { Composer, type Opening, openNew, openSaved } from "@/components/content/drafts/composer";
import { EMPTY_SEED } from "@/components/content/drafts/draft";
import { changedOf, DraftRow } from "@/components/content/drafts/row";
import { BarActions } from "@/components/frame";
import { type Loaded, useCommand } from "@/hooks/command";
import { type Pages, usePages } from "@/hooks/pages";
import { useShowing } from "@/showing";

// Content's Drafts (docs/content.md, §4.5), as a Linear list view across the panel: the org's
// posts being written, drafts in its Publora, the latest made first, a page at a time as it
// scrolls. A row opens the draft in the composer; "+ New draft", the screen's one primary
// action, opens it empty. Drafts come from ideas too ("Draft a post" on one), from
// refs, and from Claude (draft_publication). One made in Publora's app shows like any other.
// Once scheduled, a draft leaves this list for Scheduled (scheduled.tsx).
//
//   Content › Drafts                                                       (+ New draft)
//   ───────────────────────────────────────────────────────────────────────────────────
//   (J)(J)  Hiring is a team sport.  And most teams play it alone…  💡 📎 2   Oct 24
//   (J)     Three things we learned shipping Xsocial                          Oct 22
//
// A draft opens on a page of its own in the list's place (composer.tsx), "Drafts" in the bar
// going back to the list.
export function Drafts() {
	const [opened, setOpened] = useState<Opening | null>(null);
	// A draft shown from elsewhere (its card in the agent's chat) opens on its page.
	useShowing("drafts", (id) => setOpened(openSaved(id)));
	if (opened !== null) {
		return <Composer key={opened.key} opening={opened} onBack={() => setOpened(null)} />;
	}
	return <List onOpen={setOpened} />;
}

// The list, and "+ New draft", the screen's action, in the bar (and in the empty state too,
// without any draft).
function List({ onOpen }: { onOpen: (opening: Opening) => void }) {
	const [channels] = useCommand(api.channels, "", { topics: CHANNEL_TOPICS });
	const [drafts, more] = usePages((from) => api.publications("draft", from), "drafts", {
		id: (draft) => draft.id,
		topics: ["publications", "content-tags", "ideas"],
	});
	const onNew = () => onOpen(openNew(EMPTY_SEED));
	return (
		<>
			<BarActions>
				<NewDraft onNew={onNew} />
			</BarActions>
			<DraftList
				drafts={drafts}
				more={more}
				channels={loadedChannels(channels)}
				onOpen={(id) => onOpen(openSaved(id))}
				onNew={onNew}
			/>
		</>
	);
}

// "+ New draft": a draft's page, empty.
function NewDraft({ onNew }: { onNew: () => void }) {
	return (
		<Button variant="primary" onClick={onNew} className="flex items-center gap-1.5">
			<Plus aria-hidden="true" className="size-4" />
			New draft
		</Button>
	);
}

// The drafts loaded so far, the next page asked for as the list scrolls near its end; its shape
// while the first page loads, or why there is none.
function DraftList({
	drafts,
	more,
	channels,
	onOpen,
	onNew,
}: {
	drafts: Loaded<Pages<Listed>>;
	more: (from: string) => void;
	channels: Channel[];
	onOpen: (id: string) => void;
	onNew: () => void;
}) {
	if (drafts.state === "loading") return <Loading />;
	if (drafts.state === "failed") return <Unavailable what="your drafts" />;
	if (drafts.data.items.length === 0) return <Empty onNew={onNew} />;
	return (
		<>
			<ul className="divide-y divide-hairline border-hairline border-b">
				{drafts.data.items.map((draft) => (
					<DraftRow
						key={draft.id}
						draft={draft}
						channels={channels}
						moment={changedOf(draft)}
						onOpen={() => onOpen(draft.id)}
					/>
				))}
			</ul>
			<More next={drafts.data.next} onMore={more}>
				<RowSkeleton />
			</More>
		</>
	);
}

// No draft yet, as Linear shows an empty screen: the fanned cards, what a draft is and where they
// come from, and "+ New draft".
//
//   ┌──┐
//   │▤ │╮
//   └──┘
//   No drafts yet
//   Write a post for your channels, draft one from an idea or a ref, or ask the agent…
//   (+ New draft)
function Empty({ onNew }: { onNew: () => void }) {
	return (
		<EmptyState
			art={<CardsArt />}
			title="No drafts yet"
			text="Write a post for your channels, draft one from an idea or a ref, or ask the agent to write one in your voice. Each is a draft in your Publora until you schedule it."
			action={<NewDraft onNew={onNew} />}
		/>
	);
}

// A few rows' shape while they load.
function Loading() {
	return (
		<div className="divide-y divide-hairline">
			<span className="sr-only">Loading your drafts</span>
			<RowSkeleton />
			<RowSkeleton />
			<RowSkeleton />
		</div>
	);
}

function RowSkeleton() {
	return (
		<div className="flex h-11 items-center gap-3 px-6">
			<Skeleton className="size-6 rounded-full" />
			<Skeleton className="h-4 w-1/3" />
			<Skeleton className="h-4 w-1/4" />
			<Skeleton className="ms-auto h-4 w-14" />
		</div>
	);
}
