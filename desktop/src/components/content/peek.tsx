import { Button, IconButton, MarkdownEditor, Menu, SidePeek, Skeleton } from "@xsocial/ui";
import { FilePen, Trash2 } from "lucide-react";
import { type RefObject, useRef } from "react";

import { api, attempt, type ContentTag, type Idea, type IdeaGroup } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { AskAgent, ideaReference } from "@/components/content/ask";
import { summary } from "@/components/content/board";
import { IdeaIssues } from "@/components/content/issues";
import { library } from "@/components/content/library";
import { TagLabel, TagMenu } from "@/components/content/tags";
import { useAutosave } from "@/hooks/autosave";
import { type Loaded, useCommand } from "@/hooks/command";
import { useFrame } from "@/hooks/frame";

// An idea opened in its side peek (Notion-style), to write it out: a rich editor that reads as
// it will (headings, lists, to-dos, quotes, code, images, videos, files), typed as markdown or
// through "/", saved a moment after each pause and when the peek closes. A file pasted, dropped
// or picked in goes to the org's library as its content (library.ts). Above it, the group it is
// in, its tags, the agent (to draft from it, components/content/ask.tsx), remove, and last, at the
// top right as a page's primary action, "Draft a post" (a draft's page, in the board's place,
// from its text and files).
//
//   ┌──────────────────────────────────────────────────────────┐
//   │ (Drafting ▾) (Hiring) 🏷       ➤ 🗑  (✎ Draft a post)  [×] │
//   │                                                          │
//   │ Issues                                       (+) (🔗)    │
//   │ ◔ #42 Draft the hiring post               (j) jane       │
//   │ ──────────────────────────────────────────────────────── │
//   │ Why we hire slowly                                       │
//   │ • one bad hire costs a year                              │
//   └──────────────────────────────────────────────────────────┘
//
// Keyed by the idea, so opening another starts afresh (and saves what was being written).
export function IdeaPeek({
	id,
	groups,
	tags,
	onClose,
	onDraft,
}: {
	id: string;
	groups: IdeaGroup[];
	tags: ContentTag[];
	onClose: () => void;
	// Drafts a post from the idea, as it is written now.
	onDraft: (idea: Idea) => void;
}) {
	const [idea] = useCommand(() => api.idea(id), id);
	const { panel } = useFrame();
	// The text as last written, which the idea loaded may not hold yet (its save waits for a
	// pause): what "Draft a post" drafts from.
	const written = useRef<string | null>(null);
	return (
		<SidePeek
			open
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
			title={titleOf(idea)}
			container={panel}
			actions={
				<Bar
					idea={idea}
					groups={groups}
					tags={tags}
					written={written}
					onClose={onClose}
					onDraft={onDraft}
				/>
			}
		>
			<Body idea={idea} written={written} />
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
	written,
	onClose,
	onDraft,
}: {
	idea: Loaded<Idea>;
	groups: IdeaGroup[];
	tags: ContentTag[];
	written: RefObject<string | null>;
	onClose: () => void;
	onDraft: (idea: Idea) => void;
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
			<AskAgent
				hint="Have it draft a post from this idea, from the strategy, for the channel you name."
				draft="Let's draft a post from this idea. "
				about={ideaReference(asWritten(shown, written.current))}
			/>
			<IconButton
				label="Remove this idea"
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={async () => {
					if (await attempt(() => api.removeIdea(shown.id))) onClose();
				}}
			/>
			<Button
				variant="primary"
				icon={<FilePen aria-hidden="true" />}
				onClick={() => onDraft(asWritten(shown, written.current))}
			>
				Draft a post
			</Button>
		</>
	);
}

// The idea with its text as last written; as loaded when nothing was written since (or what was
// is blank, which isn't saved either).
function asWritten(idea: Idea, written: string | null): Idea {
	if (written === null || written.trim() === "") return idea;
	return { ...idea, body: written };
}

// The idea's issues, then its text: who is on it above what it says.
function Body({ idea, written }: { idea: Loaded<Idea>; written: RefObject<string | null> }) {
	if (idea.state === "loading") return <Loading />;
	if (idea.state === "failed") return <Unavailable what="this idea" />;
	return (
		<>
			<div className="mb-3 border-hairline border-b pb-2">
				<IdeaIssues idea={idea.data} />
			</div>
			<Writer idea={idea.data} written={written} />
		</>
	);
}

// A text left empty is not saved (an idea keeps some words): the last one saved stays. What is
// written is kept in `written` at once, before its save.
function Writer({ idea, written }: { idea: Idea; written: RefObject<string | null> }) {
	const save = useAutosave(async (body: string) => {
		if (body.trim() === "") return;
		await api.updateIdea({ id: idea.id, change: { body } });
	}, idea.id);
	return (
		<MarkdownEditor
			value={idea.body}
			onChange={(body) => {
				written.current = body;
				save(body);
			}}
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
