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
import { type RefObject, useRef } from "react";

import { api, attempt, type ContentTag, type Idea, type IdeaGroup } from "@/api";
import { ideaTalk, Thread } from "@/components/comments/thread";
import { Unavailable } from "@/components/common/unavailable";
import { AskAgent, ideaReference } from "@/components/content/ask";
import { summary } from "@/components/content/board";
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
import { useLivePage } from "@/live/page";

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
	id: string;
	// The board's groups, in its order, the statuses an idea moves through.
	groups: IdeaGroup[];
	tags: ContentTag[];
	// Back to the board.
	onBack: () => void;
	// Drafts a post from the idea, as it is written now.
	onDraft: (idea: Idea) => void;
}) {
	const [idea] = useCommand(() => api.idea(id), id);
	useDetail(titleOf(idea), onBack);
	useKey("Escape", onBack);
	// The text as last written, which the idea loaded may not hold yet (its save waits for a
	// pause): what "Draft a post" drafts from.
	const written = useRef<string | null>(null);
	return (
		<>
			<Body idea={idea} groups={groups} tags={tags} written={written} />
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
			<AskAgent
				hint="Have it draft a post from this idea, from the strategy, for the channel you name."
				draft="Let's draft a post from this idea. "
				about={ideaReference(asWritten(shown, written.current))}
			/>
			<IconButton
				label="Delete this idea"
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={async () => {
					if (await attempt(() => api.removeIdea(shown.id))) onBack();
				}}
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
}: {
	idea: Loaded<Idea>;
	groups: IdeaGroup[];
	tags: ContentTag[];
	written: RefObject<string | null>;
}) {
	if (idea.state === "loading") return <Loading />;
	if (idea.state === "failed") return <Unavailable what="this idea" />;
	return (
		<div className="flex h-full">
			<div className="min-w-0 flex-1 overflow-y-auto">
				<article
					className="mx-auto flex max-w-3xl flex-col gap-6 px-10 pt-8 pb-16"
					{...quoteSource(ideaReference(idea.data))}
				>
					<Writer idea={idea.data} written={written} />
					<Activity idea={idea.data} />
				</article>
			</div>
			<Sidebar label="The idea's properties">
				<Properties idea={idea.data} groups={groups} tags={tags} />
				<IdeaIssues idea={idea.data} />
			</Sidebar>
		</div>
	);
}

// A text left empty is not saved (an idea keeps some words): the last one saved stays. What is
// written is kept in `written` at once, before its save. It is written live by everyone with
// the idea open (live/page.ts).
function Writer({ idea, written }: { idea: Idea; written: RefObject<string | null> }) {
	const page = useLivePage({ kind: "idea", id: idea.id }, idea.body);
	const save = useAutosave(async (body: string) => {
		if (body.trim() === "") return;
		page.saving(body);
		await api.updateIdea({ id: idea.id, change: { body } });
	}, idea.id);
	return (
		<MarkdownEditor
			value={idea.body}
			shared={page.shared}
			onChange={(body) => {
				written.current = body;
				page.wrote(body);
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
	if (writer === null) return "someone";
	return nameOf(writer.email);
}

// Its properties: the group it is in, picked as a status, each group marked by how far along the
// board it stands (its lane's ring); its tags, picked, created and renamed from their menu; who
// wrote it; when it was last edited.
function Properties({
	idea,
	groups,
	tags,
}: {
	idea: Idea;
	groups: IdeaGroup[];
	tags: ContentTag[];
}) {
	const team = useTeamContext();
	const writer = team === null ? null : memberOf(team.members, idea.createdBy);
	const choices: Choice[] = groups.map((group, at) => ({
		value: group.id,
		label: group.name,
		icon: <Ring at={at} of={groups.length} />,
	}));
	const group = groups.find((each) => each.id === idea.groupId);
	return (
		<Card title="Properties">
			<Field name="Status">
				<Property
					aria-label="Status"
					placeholder="Move to…"
					look="row"
					choices={choices}
					value={idea.groupId}
					onChange={(groupId) => attempt(() => api.moveIdea({ id: idea.id, groupId, index: 0 }))}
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
						onTag={(tagIds) => api.updateIdea({ id: idea.id, change: { tagIds } })}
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
