import { IconButton, MarkdownEditor, Menu, SidePeek, Skeleton } from "@xsocial/ui";
import { Trash2 } from "lucide-react";

import { api, attempt, type ContentTag, type Idea, type IdeaGroup } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { summary } from "@/components/content/board";
import { library } from "@/components/content/library";
import { TagLabel, TagMenu } from "@/components/content/tags";
import { useAutosave } from "@/hooks/autosave";
import { type Loaded, useCommand } from "@/hooks/command";
import { useFrame } from "@/hooks/frame";

// An idea opened in its side peek (Notion-style), to write it out: a rich editor that reads as
// it will (headings, lists, to-dos, quotes, code, images, videos, files), typed as markdown or
// through "/", saved a moment after each pause and when the peek closes. A file pasted, dropped
// or picked in goes to the org's library as its content (library.ts). Above it, the group it is
// in, its tags, and remove.
//
//   ┌──────────────────────────────────────────┐
//   │ (Drafting ▾) (Hiring) 🏷        🗑   [×]   │
//   │                                          │
//   │ Why we hire slowly                       │
//   │ • one bad hire costs a year              │
//   └──────────────────────────────────────────┘
//
// Keyed by the idea, so opening another starts afresh (and saves what was being written).
export function IdeaPeek({
	id,
	groups,
	tags,
	onClose,
}: {
	id: string;
	groups: IdeaGroup[];
	tags: ContentTag[];
	onClose: () => void;
}) {
	const [idea] = useCommand(() => api.idea(id), id);
	const { panel } = useFrame();
	return (
		<SidePeek
			open
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
			title={titleOf(idea)}
			container={panel}
			actions={<Bar idea={idea} groups={groups} tags={tags} onClose={onClose} />}
		>
			<Body idea={idea} />
		</SidePeek>
	);
}

// The peek's name for screen readers: the idea's title, once loaded.
function titleOf(idea: Loaded<Idea>): string {
	if (idea.state !== "ready") return "Idea";
	return summary(idea.data.body);
}

function Bar({
	idea,
	groups,
	tags,
	onClose,
}: {
	idea: Loaded<Idea>;
	groups: IdeaGroup[];
	tags: ContentTag[];
	onClose: () => void;
}) {
	if (idea.state !== "ready") return null;
	const shown = idea.data;
	return (
		<>
			<Menu
				aria-label="Its group"
				value={shown.groupId}
				options={groups.map((group) => ({ value: group.id, label: group.name }))}
				onChange={(groupId) => attempt(() => api.moveIdea({ id: shown.id, groupId, index: 0 }))}
			/>
			{shown.tags.map((tag) => (
				<TagLabel key={tag.id} tag={tag} />
			))}
			<TagMenu
				has={shown.tags}
				tags={tags}
				onTag={(tagIds) => api.updateIdea({ id: shown.id, change: { tagIds } })}
			/>
			<span className="ms-auto" />
			<IconButton
				label="Remove this idea"
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={async () => {
					if (await attempt(() => api.removeIdea(shown.id))) onClose();
				}}
			/>
		</>
	);
}

function Body({ idea }: { idea: Loaded<Idea> }) {
	if (idea.state === "loading") return <Loading />;
	if (idea.state === "failed") return <Unavailable what="this idea" />;
	return <Writer idea={idea.data} />;
}

// A text left empty is not saved (an idea keeps some words): the last one saved stays.
function Writer({ idea }: { idea: Idea }) {
	const save = useAutosave(async (body) => {
		if (body.trim() === "") return;
		await api.updateIdea({ id: idea.id, change: { body } });
	}, idea.id);
	return (
		<MarkdownEditor
			value={idea.body}
			onChange={save}
			label="The idea"
			placeholder="Write it out, or type / for headings, lists, images…"
			library={library}
		/>
	);
}

// An idea's shape while it loads: a title and a few lines.
function Loading() {
	return (
		<div className="flex flex-col gap-3">
			<span className="sr-only">Loading the idea</span>
			<Skeleton className="h-8 w-2/3" />
			<Skeleton className="h-4 w-full" />
			<Skeleton className="h-4 w-5/6" />
		</div>
	);
}
