import type { LiveItem } from "@xsocial/common";
import {
	IconButton,
	ModeButton,
	type QuoteSource,
	quoteSource,
	type Reference,
	Skeleton,
	TextEditor,
	Tooltip,
	useLatest,
} from "@xsocial/ui";
import { Check, Eye, LoaderCircle, PenLine, Trash2, TriangleAlert } from "lucide-react";
import { type ReactElement, useCallback, useEffect, useRef, useState } from "react";

import {
	api,
	type Channel,
	type ContentTag,
	type Platform,
	type Problem,
	type Publication,
	type PublicationStatus,
} from "@/api";
import type { Topic } from "@/changes";
import { connectionName } from "@/components/common/connection";
import { Unavailable } from "@/components/common/unavailable";
import { Viewers } from "@/components/common/viewers";
import { AskAgent, postReference } from "@/components/content/ask";
import { byPlatform, CHANNEL_TOPICS, PLATFORM_NAMES } from "@/components/content/channels";
import { BoostSection } from "@/components/content/drafts/boost";
import { loadedChannels } from "@/components/content/drafts/channels";
import { type Checking, useChecking } from "@/components/content/drafts/checking";
import { askedOf, EMPTY_SEED, type Seed, titleOf } from "@/components/content/drafts/draft";
import {
	type Live,
	noteSaving,
	sharedOf,
	takeOutside,
	useLive,
	useSharedChannels,
} from "@/components/content/drafts/live";
import { Preview, type Previewed } from "@/components/content/drafts/preview";
import { Properties } from "@/components/content/drafts/properties";
import { type Draft, useDraft } from "@/components/content/drafts/saving";
import { SendActions } from "@/components/content/drafts/sending";
import { Sent } from "@/components/content/drafts/sent";
import { useShown } from "@/components/content/drafts/shown";
import { library } from "@/components/content/library";
import { FileDrop } from "@/components/content/refs/drop";
import { BarActions } from "@/components/frame";
import { type Loaded, useCommand } from "@/hooks/command";
import { useDetail } from "@/hooks/frame";

/**
 * What a saved post (`api.publication`), as its page loads and follows it, changes with:
 * "publications" itself; "content-tags", whose names it shows; "ideas", as an idea removed leaves
 * its `ideaId`; "refs", as a ref removed leaves its `refIds`.
 */
const PUBLICATION_TOPICS: readonly Topic[] = ["publications", "content-tags", "ideas", "refs"];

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

// Whether the page shows the draft being written, or as a channel's feed would show it.
type Mode = "write" | "preview";

// A post written on a page of its own, as a blog editor writes one, in the screen's place: the
// bar names it after the screen ("Content › Drafts › Hiring is a team sport."), the steps before
// it going back. The text fills a wide column, the limits it breaks under it, checked as the
// writing pauses; the draft's properties (where it goes, its files, a first comment, its tags)
// fill a column on the right. Files dropped anywhere on the page go into the library and the
// draft. In the bar, as icons: whether it is saved (a check), Write (a pen) and Preview (an eye:
// the post as each of its platforms would show it, one under the other), and Delete; then its
// one primary action, Schedule (or Reschedule, with Back to draft), Publish now at its picker's
// foot (sending.tsx).
//
//   Content › Drafts › Hiring is a team sport.          ✓  (✎) 👁  🗑  (Schedule)
//   ┌──────────────────────────────────────────────────┬───────────────────────────┐
//   │                                                  │ Status    ● Draft         │
//   │   Hiring is a team sport, and most teams play    │ Channels                  │
//   │   it alone…                                      │ (JM) Jane Mock LinkedIn ✓ │
//   │                                                  │ Files                     │
//   │   ⚠ X takes 280 characters; this is 312          │ 📎 Add files              │
//   │                                                  │ First comment             │
//   │                                                  │ Tags                      │
//   └──────────────────────────────────────────────────┴───────────────────────────┘
//
// It is a draft in Publora from its first saved word: made once it has some text and a channel,
// then saved a moment after each pause and as the page closes.
export function Composer({ opening, onBack }: { opening: Opening; onBack: () => void }) {
	if (opening.id === null) {
		return <Writer key={opening.key} start={null} seed={opening.seed} onBack={onBack} />;
	}
	return <Saved key={opening.key} id={opening.id} onBack={onBack} />;
}

// A saved draft: its shape while Publora answers, then the writer, from what it first answered.
// The writer stays once shown, whatever later reads say (each save reads it again): one that
// fails meanwhile (offline a moment) never takes away what is being written.
function Saved({ id, onBack }: { id: string; onBack: () => void }) {
	const [publication] = useCommand(() => api.publication(id), id, {
		topics: PUBLICATION_TOPICS,
	});
	const [first, setFirst] = useState<Publication | null>(null);

	// The first answer kept, and the page shown from it from then on.
	if (first === null && publication.state === "ready") {
		setFirst(publication.data);
		return <Opened publication={publication.data} onBack={onBack} />;
	}
	if (first !== null) return <Opened publication={first} onBack={onBack} />;
	if (publication.state === "failed") return <Missing onBack={onBack} />;
	return <Loading onBack={onBack} />;
}

// A saved post's page by where it stands: the writer while it can change (a draft, or one
// waiting for its time); else, out, going out or failed, read-only (sent.tsx).
function Opened({ publication, onBack }: { publication: Publication; onBack: () => void }) {
	if (!EDITABLE.includes(publication.status))
		return <Sent publication={publication} onBack={onBack} />;
	return <Writer start={publication} seed={EMPTY_SEED} onBack={onBack} />;
}

// Where a post stands while Publora takes changes to it.
const EDITABLE: PublicationStatus[] = ["draft", "scheduled"];

// The draft being written, from what is saved (`start`; null for a new one) or its seed.
function Writer({
	start,
	seed,
	onBack,
}: {
	start: Publication | null;
	seed: Seed;
	onBack: () => void;
}) {
	// Written live with its other editors once saved (live.ts): the room, once known, notes the
	// draft's saves as its own, fills from what is written here, and picks its channels.
	const noting = useRef<Live | null>(null);
	const draft = useDraft({ start, seed, onSaving: (change) => noteSaving(noting.current, change) });
	const writtenNow = useLatest(draft.written);
	const live = useLive(start, () => writtenNow.current);
	useEffect(() => {
		noting.current = live;
	});
	useFollowed(draft, live);
	const pick = usePick(draft, live);
	const [channels] = useCommand(api.channels, "", { topics: CHANNEL_TOPICS });
	const [tags] = useCommand(api.contentTags, "", { topics: ["content-tags"] });
	const [mode, setMode] = useState<Mode>("write");
	const { saved, written, waiting } = draft;
	const checking = useChecking(askedOf({ saved, written, waiting }), mediaOf(saved));
	const shown = useShown(draft);
	useDetail(titleOf(written.content), onBack);

	// What each preview shows, its platform's limit put in for each.
	const previewed: Previewed = {
		content: written.content,
		firstComment: written.firstComment,
		files: shown,
		takes: null,
	};

	return (
		<>
			<BarActions>
				<Viewers item={roomOf(start)} size="sm" />
				<span className="flex items-center gap-1">
					<Standing draft={draft} />
					<ModeButton
						label="Write"
						icon={<PenLine aria-hidden="true" />}
						active={mode === "write"}
						onClick={() => setMode("write")}
					/>
					<ModeButton
						label="Preview"
						hint="As each of its platforms would show it"
						icon={<Eye aria-hidden="true" />}
						active={mode === "preview"}
						onClick={() => setMode("preview")}
					/>
				</span>
				<AskAgent
					hint="Revise it, shorten it, add a hook: it changes the draft here as you watch."
					draft={askOf(saved)}
					about={aboutOf(saved)}
				/>
				<Delete draft={draft} onBack={onBack} />
				<SendActions draft={draft} onBack={onBack} />
			</BarActions>
			<FileDrop
				onFiles={(files) => addDropped(draft, files)}
				title="Drop to add to the draft"
				note="Files are kept in your library too"
			>
				<div className="flex flex-1" {...quoteSource(draftSourceOf(saved))}>
					<div className="min-w-0 flex-1 px-10 py-12">
						<Body
							mode={mode}
							draft={draft}
							checking={checking}
							channels={previewableOf(channels, written.channels)}
							previewed={previewed}
							live={live}
						/>
						<ScheduledBoost saved={saved} channels={channels} />
					</div>
					<Properties
						draft={draft}
						channels={channels}
						tags={loadedTags(tags)}
						live={live}
						pick={pick}
					/>
				</div>
			</FileDrop>
		</>
	);
}

// Publora's post, read again whenever something changed once the draft is made, each read handed
// to the draft to take in (saving.ts, `takeIn`): what the agent changes shows here as it goes,
// unless the user is mid-edit. Quiet: a read that fails keeps what is shown. Written live, the
// read is only noted as saved, and the keeper takes an outside edit into the room (live.ts).
function useFollowed(draft: Draft, live: Live | null) {
	const id = idOf(draft.saved);
	const [reread] = useCommand(() => readOf(id), keyOf(id), {
		topics: PUBLICATION_TOPICS,
		quiet: true,
	});
	const takeIn = useLatest((latest: Publication) => {
		if (live === null) return draft.takeIn(latest);
		draft.note(latest);
		takeOutside(live, latest, draft.written);
	});
	useEffect(() => {
		if (reread.state === "ready" && reread.data !== null) takeIn.current(reread.data);
	}, [reread, takeIn]);
}

// How the channels are picked: in the room, written live, which tells the draft back as they
// change, anyone's pick alike (live.ts); else into the draft at once.
function usePick(draft: Draft, live: Live | null): (picked: string[]) => void {
	const writing = useLatest(draft.write);
	const picked = useCallback((channels: string[]) => writing.current({ channels }), [writing]);
	const shared = useSharedChannels(live, picked);
	if (shared !== null) return shared;
	return picked;
}

// Where text quoted to the agent from the composer is from: the post, once made; a draft not
// made yet has nothing to read it by.
function draftSourceOf(saved: Publication | null): QuoteSource {
	if (saved === null) return { title: "the draft being written", kind: null, id: null };
	return postReference(saved);
}

// The draft as its room names it, for who else has it open; none for a new one, written alone.
function roomOf(start: Publication | null): LiveItem | null {
	if (start === null) return null;
	return { kind: "publication", id: start.id };
}

function idOf(saved: Publication | null): string | null {
	if (saved === null) return null;
	return saved.id;
}

// The post `id` as Publora has it now; nothing before it is made.
function readOf(id: string | null): Promise<Publication | null> {
	if (id === null) return Promise.resolve(null);
	return api.publication(id);
}

function keyOf(id: string | null): string {
	if (id === null) return "unmade";
	return id;
}

// What the agent's chat starts with for this draft, the draft itself attached as its card above
// it (`attachedOf`): nothing quoted from it, as a quote in another script scrambles the line.
// None before it is made.
function askOf(saved: Publication | null): string | null {
	if (saved === null) return null;
	return "Let's work on this draft. ";
}

// The draft as its chip names it; none before it is made.
function aboutOf(saved: Publication | null): Reference | null {
	if (saved === null) return null;
	return postReference(saved);
}

// Files dropped on the draft: each added to the library, then all put in the draft, in the
// order dropped. One that fails to upload says why in a toast (the library's) and is left out.
async function addDropped(draft: Draft, files: File[]) {
	const added = await Promise.all(files.map((file) => library.add(file)));
	const embeds = added.filter((embed) => embed !== null);
	if (embeds.length > 0) draft.addFiles(embeds);
}

// The page's main column: the text being written, with its limits under it; or the post as each
// of its channels would show it.
function Body({
	mode,
	draft,
	checking,
	channels,
	previewed,
	live,
}: {
	mode: Mode;
	draft: Draft;
	checking: Checking;
	channels: Channel[];
	previewed: Previewed;
	// The draft's room, written live (live.ts): its text is the room's.
	live: Live | null;
}) {
	if (mode === "preview") {
		return <Previewing channels={channels} checking={checking} previewed={previewed} />;
	}
	return (
		<div className="mx-auto flex w-full max-w-2xl flex-col gap-5">
			<TextEditor
				value={draft.written.content}
				onChange={(content) => draft.write({ content })}
				label="The post"
				placeholder="What do you want to share?"
				format="post"
				focusOnMount
				className="min-h-72 text-body-lg text-ink"
				shared={sharedOf(live, "content")}
			/>
			<Limits picked={draft.written.channels.length} checking={checking} />
		</div>
	);
}

// Under a scheduled post's text, its advocates' boost, planned for when it goes out (boost.tsx);
// nothing for a draft, which has none yet.
function ScheduledBoost({
	saved,
	channels,
}: {
	saved: Publication | null;
	channels: Loaded<Channel[]>;
}) {
	if (saved === null || saved.status !== "scheduled") return null;
	return (
		<div className="mx-auto mt-12 w-full max-w-2xl">
			<BoostSection publication={saved.id} channels={loadedChannels(channels)} />
		</div>
	);
}

// The post as each of its platforms would show it, one platform under the other at a feed's
// width (two LinkedIn accounts make one LinkedIn preview), each named by its platform and the
// accounts it goes out on, the characters past the platform's limit marked; a word on where
// they come from with no channel at all.
//
//   LinkedIn  Jane Mock, Acme Mock
//   ┌ LinkedIn's post ┐
//   X  Jane Mock
//   ┌ X's post ┐
function Previewing({
	channels,
	checking,
	previewed,
}: {
	channels: Channel[];
	checking: Checking;
	previewed: Previewed;
}) {
	if (channels.length === 0) {
		return (
			<div className="mx-auto flex max-w-sm flex-col items-center gap-1 py-14 text-center">
				<Eye aria-hidden="true" className="mb-2 size-5 text-faint" />
				<p className="text-label-sm text-ink">Nothing to preview on</p>
				<p className="text-body-sm text-mute">
					Connect a channel on Publora to see it as it shows.
				</p>
			</div>
		);
	}
	return (
		<div className="mx-auto flex w-full max-w-[34rem] flex-col gap-10">
			{byPlatform(channels).map((group) => (
				<PlatformPreview
					key={group.platform}
					group={group}
					previewed={{ ...previewed, takes: takesOf(checking, group.platform) }}
				/>
			))}
		</div>
	);
}

// One platform's preview, under its name and the accounts it goes out on, drawn as the first of
// them posts it: the post reads the same on each.
//
//   LinkedIn  Jane Mock, Acme Mock
//   ┌ Jane Mock's post ┐
function PlatformPreview({
	group,
	previewed,
}: {
	group: { platform: Platform; channels: Channel[] };
	previewed: Previewed;
}) {
	const first = group.channels.at(0);
	if (first === undefined) return null;
	const name = PLATFORM_NAMES[group.platform];
	return (
		<section aria-label={name} className="flex flex-col gap-2.5">
			<h3 className="flex min-w-0 items-baseline gap-2 text-body-sm">
				<span className="shrink-0 text-ink">{name}</span>
				<span className="truncate text-mute">{group.channels.map(connectionName).join(", ")}</span>
			</h3>
			<Preview channel={first} previewed={previewed} />
		</section>
	);
}

// The channels a draft is previewed on: those picked for it, else, before any is, every one;
// none while they load.
function previewableOf(channels: Loaded<Channel[]>, picked: string[]): Channel[] {
	if (channels.state !== "ready") return [];
	const chosen = channels.data.filter((channel) => picked.includes(channel.platformId));
	if (chosen.length > 0) return chosen;
	return channels.data;
}

// How many characters `channel`'s platform takes, from the last check; null until then.
function takesOf(checking: Checking, platform: Platform): number | null {
	if (checking.checked === null) return null;
	const room = checking.checked.room.find((each) => each.platform === platform);
	if (room === undefined) return null;
	return room.takes;
}

// Delete, for a saved draft: it goes from Publora, and the page back to where it came from.
// A hairline before it sets it apart from Write and Preview, which change only what is shown.
function Delete({ draft, onBack }: { draft: Draft; onBack: () => void }) {
	if (draft.saved === null) return null;
	return (
		<>
			<span aria-hidden="true" className="h-5 w-px bg-hairline" />
			<IconButton
				label="Delete this draft"
				hint="Deletes it in Publora, for everyone in your org."
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={async () => {
					if (await draft.remove()) onBack();
				}}
			/>
		</>
	);
}

// The ids of a saved draft's files, whose change checks it again; none before it is made.
function mediaOf(saved: Publication | null): string[] {
	if (saved === null) return [];
	return saved.media.map((medium) => medium.id);
}

// The tags to pick from: none until they load, or if they failed (their toast says why).
function loadedTags(tags: Loaded<ContentTag[]>): ContentTag[] {
	if (tags.state !== "ready") return [];
	return tags.data;
}

// Whether the draft is saved, in the bar: a check once it is (its tooltip says "Saved"); else,
// in words, what it waits for before it can be.
//
//   ✓            Saving…            Pick a channel to save it
function Standing({ draft }: { draft: Draft }) {
	if (draft.saving) {
		return (
			<StandingIcon
				says="Saving…"
				icon={<LoaderCircle aria-hidden="true" className="size-4 animate-spin" />}
			/>
		);
	}
	if (draft.saved !== null) {
		return <StandingIcon says="Saved" icon={<Check aria-hidden="true" className="size-4" />} />;
	}
	return (
		<span role="status" className="text-body-sm text-faint">
			{standingOf(draft)}
		</span>
	);
}

// Saving or saved, as an icon in a slot the size of the bar's buttons, so the bar never shifts
// as one gives way to the other; what it says in its tooltip and to screen readers.
function StandingIcon({ says, icon }: { says: string; icon: ReactElement }) {
	return (
		<Tooltip label={says}>
			<span role="status" className="flex size-8 items-center justify-center text-faint">
				{icon}
				<span className="sr-only">{says}</span>
			</span>
		</Tooltip>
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

// Under the text: the limits it breaks, only when it breaks some; a word on why it can't be
// checked; nothing before a channel is picked.
//
//   ⚠ X takes 280 characters; this is 312
function Limits({ picked, checking }: { picked: number; checking: Checking }) {
	if (picked === 0) return null;
	if (checking.failed !== null) return <Warning says={checking.failed} />;
	if (checking.checked === null) return null;
	const { problems } = checking.checked;
	if (problems.length === 0) return null;
	return (
		<ul className="flex flex-col gap-1">
			{problems.map((problem) => (
				<ProblemLine key={`${problem.platform}:${problem.says}`} problem={problem} />
			))}
		</ul>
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

// A draft that couldn't be read (deleted meanwhile, or Publora out of reach).
function Missing({ onBack }: { onBack: () => void }) {
	useDetail("Draft", onBack);
	return <Unavailable what="this draft" />;
}

// The page's shape while Publora answers: a few lines of text, and the properties' column.
function Loading({ onBack }: { onBack: () => void }) {
	useDetail("Draft", onBack);
	return (
		<div className="flex min-h-full">
			<span className="sr-only">Loading the draft</span>
			<div className="mx-auto flex w-full max-w-2xl flex-1 flex-col gap-3 px-10 py-12">
				<Skeleton className="h-5 w-full" />
				<Skeleton className="h-5 w-5/6" />
				<Skeleton className="h-5 w-2/3" />
			</div>
			<div className="flex w-80 shrink-0 flex-col gap-3 border-hairline border-s px-6 py-6">
				<Skeleton className="h-5 w-1/2" />
				<Skeleton className="h-6 w-full" />
				<Skeleton className="h-6 w-4/5" />
			</div>
		</div>
	);
}
