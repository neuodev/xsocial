import type { IdeaGroupId, IdeaId } from "@xsocial/common";
import {
	Button,
	type Choice,
	IconButton,
	MarkdownEditor,
	Property,
	quoteSource,
	Skeleton,
} from "@xsocial/ui";
import { FilePen, Trash2 } from "lucide-react";
import { type RefObject, startTransition, useOptimistic, useRef } from "react";

import {
	api,
	type ContentTag,
	type Idea,
	type IdeaChange,
	type IdeaGroup,
	IdeaSchema,
	toastFailure,
} from "@/api";
import { ideaTalk, Thread } from "@/components/comments/thread";
import { Unavailable } from "@/components/common/unavailable";
import { Viewers } from "@/components/common/viewers";
import { AskAgent, ideaReference } from "@/components/content/ask";
import { IDEA_TOPICS, summary } from "@/components/content/board";
import { IdeaIssues } from "@/components/content/issues";
import { library } from "@/components/content/library";
import { Ring } from "@/components/content/ring";
import { TagLabel, TagMenu } from "@/components/content/tags";
import { BarActions } from "@/components/frame";
import { useKey } from "@/components/issues/keys";
import { memberOf, nameOf } from "@/components/issues/people";
import { Card, Field, Sidebar, SidebarSkeleton } from "@/components/issues/sidebar";
import { useTeamContext } from "@/components/issues/team";
import { MemberAvatar } from "@/components/org/avatar";
import { date } from "@/format";
import { useAutosave } from "@/hooks/autosave";
import { type Loaded, useCommand } from "@/hooks/command";
import { useDetail } from "@/hooks/frame";
import { useFresh } from "@/live/fresh";
import { useLive } from "@/live/item";
import { fillText, type LiveText, PAGE, useLiveText } from "@/live/text";

// An idea's own page, in the board's place, as an issue's is (components/issues/page.tsx): on
// the left, the idea written out, a rich editor that reads as it will (headings, lists, to-dos,
// quotes, code, images, videos, files), typed as markdown or through "/", saved a moment after
// each pause and when the page closes, a file put in going to the org's library (library.ts);
// under it, its activity, as an issue's: who made it, then its threads of comments and the box to
// write one (comments/thread.tsx). On the right, its sidebar's cards: its properties (its group, as a
// status; its tags; who wrote it, when last edited) and the issues carrying it out. Its title
// ends the panel's path, "Ideas", or Esc, going back to the board; at the bar's right, the agent
// (to draft from it, ask.tsx), delete, and "Draft a post", the page's one primary action (a
// draft's page, from its text and files).
//
//   Content › Ideas › Why we hire slowly                      ➤ 🗑  (✎ Draft a post)
//   ┌──────────────────────────────────────────┬───────────────────────────────┐
//   │ # Why we hire slowly                     │ ┌ Properties ─────────────────┐ │
//   │ • one bad hire costs a year              │ │ Status    ◔ Drafting        │ │
//   │                                          │ │ Tags      (Hiring) 🏷        │ │
//   │ Activity                                 │ │ Written   (j) jane          │ │
//   │ (j) jane created the idea · 2 days ago   │ │ Edited    Oct 26            │ │
//   │ ┌ (o) omar · Lead with the number. ───┐  │ └─────────────────────────────┘ │
//   │ └ (j) Leave a reply…             (↑) ┘  │                                 │
//   │ ┌ Leave a comment…               (↑) ┐  │                                 │
//   │                                          │ ┌ Issues ─────────── (+) (🔗) ┐ │
//   │                                          │ │ ◔ #42 Draft the post   (j)  │ │
//   └──────────────────────────────────────────┴───────────────────────────────┘
//
// Keyed by the idea, so opening another starts afresh (and saves what was being written).
export function IdeaPage({
	id,
	groups,
	tags,
	onBack,
	onDraft,
}: {
	id: IdeaId;
	// The board's groups, in its order, the statuses an idea moves through.
	groups: IdeaGroup[];
	tags: ContentTag[];
	// Back to the board.
	onBack: () => void;
	// Drafts a post from the idea, as it is written now.
	onDraft: (idea: Idea) => void;
}) {
	const [idea, reload] = useCommand(() => api.idea(id), id, { topics: IDEA_TOPICS });
	useDetail(titleOf(idea), onBack);
	useKey("Escape", onBack);
	// The text as last written, which the idea loaded may not hold yet (its save waits for a
	// pause): what "Draft a post" drafts from.
	const written = useRef<string | null>(null);
	return (
		<>
			<Body idea={idea} groups={groups} tags={tags} written={written} reload={reload} />
			<Actions idea={idea} written={written} onBack={onBack} onDraft={onDraft} />
		</>
	);
}

// The path's last step: the idea's title (its first line), once loaded.
function titleOf(idea: Loaded<Idea>): string | null {
	if (idea.state !== "ready") return null;
	return summary(idea.data.body);
}

// The bar's right end: the agent, delete, and "Draft a post", once the idea is loaded.
function Actions({
	idea,
	written,
	onBack,
	onDraft,
}: {
	idea: Loaded<Idea>;
	written: RefObject<string | null>;
	onBack: () => void;
	onDraft: (idea: Idea) => void;
}) {
	if (idea.state !== "ready") return null;
	const shown = idea.data;
	return (
		<BarActions>
			<Viewers item={{ kind: "idea", id: shown.id }} size="sm" />
			<AskAgent
				hint="Have it draft a post from this idea, from the strategy, for the channel you name."
				draft="Let's draft a post from this idea. "
				about={ideaReference(asWritten(shown, written.current))}
			/>
			<IconButton
				label="Delete this idea"
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={() => removeAtOnce(shown.id, onBack)}
			/>
			<Button
				variant="primary"
				icon={<FilePen aria-hidden="true" />}
				onClick={() => onDraft(asWritten(shown, written.current))}
			>
				Draft a post
			</Button>
		</BarActions>
	);
}

// The idea with its text as last written; as loaded when nothing was written since (or what was
// is blank, which isn't saved either).
function asWritten(idea: Idea, written: string | null): Idea {
	if (written === null || written.trim() === "") return idea;
	return { ...idea, body: written };
}

function Body({
	idea,
	groups,
	tags,
	written,
	reload,
}: {
	idea: Loaded<Idea>;
	groups: IdeaGroup[];
	tags: ContentTag[];
	written: RefObject<string | null>;
	// Loads the idea again, settling once it has: what a change to its issues holds out for.
	reload: () => Promise<void>;
}) {
	if (idea.state === "loading") return <Loading />;
	if (idea.state === "failed") return <Unavailable what="this idea" />;
	return (
		<Opened loaded={idea.data} groups={groups} tags={tags} written={written} reload={reload} />
	);
}

// Deletes the idea optimistically: back to the board at once, which loads again without it; a
// refusal toasts, and the board's reload shows it still there.
function removeAtOnce(id: IdeaId, onBack: () => void) {
	onBack();
	toastFailure(api.removeIdea(id));
}

// An idea's saves, their answers shared for every window to show (live/fresh.ts): what it says
// and its tags (`update_idea`), and the group it is in (`move_idea`).
type Saves = {
	update: (change: IdeaChange) => Promise<void>;
	move: (groupId: IdeaGroupId) => Promise<void>;
};

// The loaded idea's two columns, written live by everyone with it open (live/): its text shared
// as it is typed, and each save's answer shared, so a tag or a move in one window shows in all
// as it is saved.
function Opened({
	loaded,
	groups,
	tags,
	written,
	reload,
}: {
	loaded: Idea;
	groups: IdeaGroup[];
	tags: ContentTag[];
	written: RefObject<string | null>;
	reload: () => Promise<void>;
}) {
	const live = useLive({ kind: "idea", id: loaded.id }, (doc) => {
		fillText(doc, PAGE, "page", loaded.body);
	});
	const [idea, answered] = useFresh(live, loaded, IdeaSchema);
	const text = useLiveText(live, { part: PAGE, format: "page", saved: idea.body });
	const saves: Saves = {
		update: async (change) => answered(await api.updateIdea({ id: idea.id, change })),
		move: async (groupId) => answered(await api.moveIdea({ id: idea.id, groupId, index: 0 })),
	};
	return (
		<div className="flex h-full">
			<div className="min-w-0 flex-1 overflow-y-auto">
				<article
					className="mx-auto flex max-w-3xl flex-col gap-6 px-10 pt-8 pb-16"
					{...quoteSource(ideaReference(idea))}
				>
					<Writer idea={idea} text={text} saves={saves} written={written} />
					<Activity idea={idea} />
				</article>
			</div>
			<Sidebar label="The idea's properties">
				<Properties idea={idea} groups={groups} tags={tags} saves={saves} />
				<IdeaIssues idea={idea} reload={reload} />
			</Sidebar>
		</div>
	);
}

// A text left empty is not saved (an idea keeps some words): the last one saved stays. What is
// written is kept in `written` at once, before its save. It is written live by everyone with
// the idea open (`text`, live/text.ts).
function Writer({
	idea,
	text,
	saves,
	written,
}: {
	idea: Idea;
	text: LiveText;
	saves: Saves;
	written: RefObject<string | null>;
}) {
	const save = useAutosave(async (body: string) => {
		if (body.trim() === "") return;
		text.saving(body);
		await saves.update({ body });
	}, idea.id);
	return (
		<MarkdownEditor
			value={idea.body}
			shared={text.shared}
			onChange={(body) => {
				written.current = body;
				text.wrote(body);
				save(body);
			}}
			label="The idea"
			placeholder="Write it out, or type / for headings, lists, images…"
			library={library}
		/>
	);
}

// Its activity, as an issue's (comments/thread.tsx): who made it and when, then the members'
// threads of comments on it, and the box to open one; nothing until the members load, as every
// line of it names one.
function Activity({ idea }: { idea: Idea }) {
	const team = useTeamContext();
	if (team === null) return null;
	return (
		<Thread
			noun="idea"
			events={[{ what: "created", at: idea.createdAt, by: idea.createdBy }]}
			talk={ideaTalk(idea.id)}
			team={team}
		/>
	);
}

// Who wrote it, by name; "someone" while the members load or for one who left the org.
function writerName(writer: ReturnType<typeof memberOf>): string {
	return nameOf(writer);
}

// Its properties: the group it is in, picked as a status, each group marked by how far along the
// board it stands (its lane's ring); its tags, picked, created and renamed from their menu; who
// wrote it; when it was last edited.
function Properties({
	idea,
	groups,
	tags,
	saves,
}: {
	idea: Idea;
	groups: IdeaGroup[];
	tags: ContentTag[];
	saves: Saves;
}) {
	const team = useTeamContext();
	const writer = team === null ? null : memberOf(team.members, idea.createdBy);
	const choices: Choice[] = groups.map((group, at) => ({
		value: group.id,
		label: group.name,
		icon: <Ring at={at} of={groups.length} />,
	}));
	// The group shows as moved at once, held until the move's answer is in (`saves.move` shares
	// it, so the idea shown has it); a refusal toasts and the group it was in shows again.
	const [groupId, show] = useOptimistic(idea.groupId);
	function move(picked: string) {
		const to = groups.find((group) => group.id === picked);
		if (to === undefined) return;
		startTransition(async () => {
			show(to.id);
			await toastFailure(saves.move(to.id));
		});
	}
	const group = groups.find((each) => each.id === groupId);
	return (
		<Card title="Properties">
			<Field name="Status">
				<Property
					aria-label="Status"
					placeholder="Move to…"
					look="row"
					choices={choices}
					value={groupId}
					onChange={move}
					trigger={<GroupNamed group={group} groups={groups} />}
				/>
			</Field>
			<Field name="Tags">
				<div className="flex min-w-0 flex-wrap items-center gap-1 px-2 py-1">
					{idea.tags.map((tag) => (
						<TagLabel key={tag.id} tag={tag} />
					))}
					<TagMenu
						has={idea.tags}
						tags={tags}
						size="sm"
						onTag={(tagIds) => saves.update({ tagIds })}
					/>
				</div>
			</Field>
			<Field name="Written by">
				<span className="flex h-8 min-w-0 items-center gap-2 px-2 text-body-sm text-ink">
					<MemberAvatar member={writer} size="xs" />
					<span className="truncate">{writerName(writer)}</span>
				</span>
			</Field>
			<Field name="Edited">
				<span className="flex h-8 items-center px-2 text-body-sm text-ink">
					{date(idea.updatedAt)}
				</span>
			</Field>
		</Card>
	);
}

// The group the status menu shows: its lane's ring and name; nothing while the groups load.
function GroupNamed({ group, groups }: { group: IdeaGroup | undefined; groups: IdeaGroup[] }) {
	if (group === undefined) return null;
	return (
		<>
			<Ring at={groups.indexOf(group)} of={groups.length} />
			<span className="truncate">{group.name}</span>
		</>
	);
}

// An idea's page while it loads: a title and a few lines, beside the sidebar.
function Loading() {
	return (
		<div className="flex h-full">
			<span className="sr-only">Loading the idea</span>
			<div className="mx-auto flex w-full max-w-3xl flex-1 flex-col gap-4 px-10 pt-8">
				<Skeleton className="h-8 w-2/3" />
				<Skeleton className="h-4 w-full" />
				<Skeleton className="h-4 w-5/6" />
			</div>
			<SidebarSkeleton />
		</div>
	);
}
