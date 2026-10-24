import { GrowingText, IconButton, SidePeek, Skeleton } from "@xsocial/ui";
import { MessageSquare, Trash2, TriangleAlert } from "lucide-react";
import { type ReactNode, useState } from "react";

import { api, type ContentTag, type Problem, type Publication, type Room } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { PLATFORM_NAMES } from "@/components/content/channels";
import { ChannelPicker } from "@/components/content/drafts/channels";
import { type Checking, useChecking } from "@/components/content/drafts/checking";
import {
	askedOf,
	EMPTY_SEED,
	linesOf,
	roomOf,
	type Seed,
	type Standing,
} from "@/components/content/drafts/draft";
import { Files } from "@/components/content/drafts/files";
import { type Draft, useDraft } from "@/components/content/drafts/saving";
import { TagLabel, TagMenu } from "@/components/content/tags";
import { type Loaded, useCommand } from "@/hooks/command";
import { useFrame } from "@/hooks/frame";

// What the composer opens on: a saved draft, by its id; or a new one from its seed (empty, an
// idea's, a ref's). `key` names it, so opening another starts afresh, saving what was pending.
export type Opening = { key: string; id: string | null; seed: Seed };

// A saved draft, opened by its id.
export function openSaved(id: string): Opening {
	return { key: id, id, seed: EMPTY_SEED };
}

// A new draft, from `seed`.
export function openNew(seed: Seed): Opening {
	return { key: crypto.randomUUID(), id: null, seed };
}

// A post written in a side peek, Buffer's composer as Linear would draw it: where it goes (the
// channels, as chips), what it says (one text for them all, growing as it is written), each
// platform's room left for it and the limits it breaks (checked as the writing pauses), its
// files, and a first comment. It is a draft in Publora from its first saved word: made once it
// has some text and a channel, then saved a moment after each pause and as the peek closes.
// In its bar: whether it is saved, its tags, and Delete. Scheduling it is stage 7's.
//
//   ┌──────────────────────────────────────────────────────────────┐
//   │ Draft  Saved                 (Hiring) 🏷              🗑  [×] │
//   ├──────────────────────────────────────────────────────────────┤
//   │ [(JM) Jane Mock  LinkedIn]  [(JM) Jane Mock  X]               │
//   │                                                              │
//   │ Hiring is a team sport, and most teams play it alone…        │
//   │                                                              │
//   │                                   LinkedIn 2,688 · X 32 over │
//   │ ⚠ X takes 280 characters; this is 312                        │
//   │ ──────────────────────────────────────────────────────────── │
//   │ [▣] team.png  Image                                          │
//   │ 📎 Add files                                                 │
//   │ 💬 First comment   Add a link, posted under it               │
//   └──────────────────────────────────────────────────────────────┘
export function Composer({ opening, onClose }: { opening: Opening; onClose: () => void }) {
	if (opening.id === null) {
		return <Writer key={opening.key} start={null} seed={opening.seed} onClose={onClose} />;
	}
	return <Saved key={opening.key} id={opening.id} onClose={onClose} />;
}

// A saved draft: its shape while Publora answers, then the writer, from what it first answered.
// The writer stays once shown, whatever later reads say (each save reads it again): one that
// fails meanwhile (offline a moment) never takes away what is being written.
function Saved({ id, onClose }: { id: string; onClose: () => void }) {
	const [publication] = useCommand(() => api.publication(id), id);
	const [first, setFirst] = useState<Publication | null>(null);

	// The first answer kept, and the writer shown from it from then on.
	if (first === null && publication.state === "ready") {
		setFirst(publication.data);
		return <Writer start={publication.data} seed={EMPTY_SEED} onClose={onClose} />;
	}
	if (first !== null) return <Writer start={first} seed={EMPTY_SEED} onClose={onClose} />;

	if (publication.state === "failed") {
		return (
			<Shell title="Draft" bar={null} onClose={onClose}>
				<Unavailable what="this draft" />
			</Shell>
		);
	}
	return (
		<Shell title="Draft" bar={null} onClose={onClose}>
			<Loading />
		</Shell>
	);
}

// The peek the composer lives in, over the screen's panel.
function Shell({
	title,
	bar,
	onClose,
	children,
}: {
	title: string;
	bar: ReactNode;
	onClose: () => void;
	children: ReactNode;
}) {
	const { panel } = useFrame();
	return (
		<SidePeek
			open
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
			title={title}
			container={panel}
			actions={bar}
		>
			{children}
		</SidePeek>
	);
}

// The draft being written, from what is saved (`start`; null for a new one) or its seed.
function Writer({
	start,
	seed,
	onClose,
}: {
	start: Publication | null;
	seed: Seed;
	onClose: () => void;
}) {
	const draft = useDraft({ start, seed });
	const [channels] = useCommand(api.channels);
	const [tags] = useCommand(api.contentTags);
	const { saved, written, waiting } = draft;
	const checking = useChecking(askedOf({ saved, written, waiting }), mediaOf(saved));
	return (
		<Shell
			title={titleOf(written.content)}
			bar={<Bar draft={draft} tags={loadedTags(tags)} onClose={onClose} />}
			onClose={onClose}
		>
			<div className="flex flex-col gap-5">
				<ChannelPicker
					channels={channels}
					picked={written.channels}
					onPick={(picked) => draft.write({ channels: picked })}
				/>
				<GrowingText
					value={written.content}
					onChange={(content) => draft.write({ content })}
					label="The post"
					placeholder="What do you want to share?"
					focusOnMount
					className="min-h-32 text-body-lg text-ink"
				/>
				<Limits picked={written.channels.length} checking={checking} />
				<div className="flex flex-col gap-3 border-hairline border-t pt-5">
					<Files draft={draft} />
					<FirstComment
						comment={written.firstComment}
						onChange={(firstComment) => draft.write({ firstComment })}
					/>
				</div>
			</div>
		</Shell>
	);
}

// The ids of a saved draft's files, whose change checks it again; none before it is made.
function mediaOf(saved: Publication | null): string[] {
	if (saved === null) return [];
	return saved.media.map((medium) => medium.id);
}

// The peek's name for screen readers: the draft's first line, or "New draft" before any.
function titleOf(content: string): string {
	const { title } = linesOf(content);
	if (title === "") return "New draft";
	return title;
}

// The tags to pick from: none until they load, or if they failed (their toast says why).
function loadedTags(tags: Loaded<ContentTag[]>): ContentTag[] {
	if (tags.state !== "ready") return [];
	return tags.data;
}

// The bar: "Draft" and whether it is saved; its tags and their menu, and Delete, once it is.
//
//   Draft  Saving…               (Hiring) 🏷                    🗑
function Bar({ draft, tags, onClose }: { draft: Draft; tags: ContentTag[]; onClose: () => void }) {
	return (
		<>
			<span className="text-label-sm text-ink">Draft</span>
			<span role="status" className="text-body-sm text-faint">
				{standingOf(draft)}
			</span>
			<SavedActions draft={draft} tags={tags} onClose={onClose} />
		</>
	);
}

// Whether the draft is saved, and what it waits for before it can be.
//
// | saving | saved | channels | text | says                        |
// | ------ | ----- | -------- | ---- | --------------------------- |
// | yes    | any   | any      | any  | Saving…                     |
// | no     | yes   | any      | any  | Saved                       |
// | no     | no    | none     | any  | Pick a channel to save it   |
// | no     | no    | some     | none | Write something to save it  |
// | no     | no    | some     | some | Not saved yet               |
export function standingOf(draft: Pick<Draft, "saving" | "saved" | "written">): string {
	if (draft.saving) return "Saving…";
	if (draft.saved !== null) return "Saved";
	if (draft.written.channels.length === 0) return "Pick a channel to save it";
	if (draft.written.content.trim() === "") return "Write something to save it";
	return "Not saved yet";
}

// What a saved draft's bar holds: its tags, their menu and Delete; nothing before it is made.
function SavedActions({
	draft,
	tags,
	onClose,
}: {
	draft: Draft;
	tags: ContentTag[];
	onClose: () => void;
}) {
	const { saved } = draft;
	if (saved === null) return null;
	return (
		<>
			<span className="ms-2 flex min-w-0 items-center gap-1.5">
				{saved.tags.map((tag) => (
					<TagLabel key={tag.id} tag={tag} />
				))}
			</span>
			<TagMenu has={saved.tags} tags={tags} onTag={draft.tag} />
			<span className="ms-auto" />
			<IconButton
				label="Delete this draft"
				hint="Deletes it in Publora, for everyone in your org."
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={async () => {
					if (await draft.remove()) onClose();
				}}
			/>
		</>
	);
}

// Under the text: each picked platform's room left, then the limits it breaks; a word on why it
// can't be checked; nothing before a channel is picked.
//
//                                        LinkedIn 2,688 · X 32 over
//   ⚠ X takes 280 characters; this is 312
function Limits({ picked, checking }: { picked: number; checking: Checking }) {
	if (picked === 0) return null;
	if (checking.failed !== null) return <Warning says={checking.failed} />;
	if (checking.checked === null) return null;
	const { room, problems } = checking.checked;
	return (
		<div className="flex flex-col gap-1.5">
			<p className="flex flex-wrap justify-end gap-x-3 text-body-sm tabular-nums">
				{room.map((each) => (
					<RoomLeft key={each.platform} room={each} />
				))}
			</p>
			<ul className="flex flex-col gap-1">
				{problems.map((problem) => (
					<ProblemLine key={`${problem.platform}:${problem.says}`} problem={problem} />
				))}
			</ul>
		</div>
	);
}

// How near its limit what is said is: grey with room, amber near it, red past it.
const STANDING_COLOURS: Record<Standing, string> = {
	room: "text-faint",
	near: "text-warning-deep",
	past: "text-error-deep",
};

// One platform's room left: "LinkedIn 2,688", "X 32 over".
function RoomLeft({ room }: { room: Room }) {
	const { says, standing } = roomOf(room);
	return (
		<span className="flex items-baseline gap-1">
			<span className="text-faint">{PLATFORM_NAMES[room.platform]}</span>
			<span className={STANDING_COLOURS[standing]}>{says}</span>
		</span>
	);
}

function ProblemLine({ problem }: { problem: Problem }) {
	return (
		<li>
			<Warning says={problem.says} />
		</li>
	);
}

function Warning({ says }: { says: string }) {
	return (
		<span className="flex items-start gap-2 text-body-sm text-warning-deep">
			<TriangleAlert aria-hidden="true" className="mt-0.5 size-3.5 shrink-0" />
			{says}
		</span>
	);
}

// The first comment, as a property row: posted under the post as it goes out, where a link
// does better than in the post itself (LinkedIn's "link in the first comment"); emptied, it is
// taken off.
//
//   💬 First comment   Add a link, posted under it
function FirstComment({
	comment,
	onChange,
}: {
	comment: string;
	onChange: (comment: string) => void;
}) {
	return (
		<div className="flex items-start gap-2">
			<span className="flex h-8 w-32 shrink-0 items-center gap-2 px-2 text-body-md text-mute">
				<MessageSquare aria-hidden="true" className="size-3.5 shrink-0" />
				First comment
			</span>
			<div className="min-w-0 flex-1 rounded-sm px-2 py-1.5 focus-within:bg-hairline-soft hover:bg-hairline-soft">
				<GrowingText
					value={comment}
					onChange={onChange}
					label="First comment"
					placeholder="Add a link, posted under it"
					className="text-body-md text-ink"
				/>
			</div>
		</div>
	);
}

// The composer's shape while Publora answers: the channels, then a few lines.
function Loading() {
	return (
		<div className="flex flex-col gap-5">
			<span className="sr-only">Loading the draft</span>
			<div className="flex gap-1.5">
				<Skeleton className="h-8 w-40 rounded-full" />
				<Skeleton className="h-8 w-32 rounded-full" />
			</div>
			<div className="flex flex-col gap-2">
				<Skeleton className="h-5 w-full" />
				<Skeleton className="h-5 w-5/6" />
				<Skeleton className="h-5 w-2/3" />
			</div>
		</div>
	);
}
