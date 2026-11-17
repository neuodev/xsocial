import { safe } from "@xsocial/common";
import { Chip, EmptyState, GrowingText, Menu, More, SEARCH, Skeleton } from "@xsocial/ui";
import { Link2, Plus, Quote, Search } from "lucide-react";
import { type ReactNode, useCallback, useState } from "react";
import { z } from "zod";

import {
	api,
	type ContentTag,
	REF_KINDS,
	type Ref,
	type RefFilter,
	type RefKind,
	toastFailure,
} from "@/api";
import type { Topic } from "@/changes";
import { Unavailable } from "@/components/common/unavailable";
import { Composer, type Opening, openNew } from "@/components/content/drafts/composer";
import { seedOfRef } from "@/components/content/drafts/draft";
import { adding } from "@/components/content/refs/adding";
import { PinboardArt } from "@/components/content/refs/art";
import { FileDrop } from "@/components/content/refs/drop";
import { type Group, groupsOf } from "@/components/content/refs/groups";
import { RefPeek } from "@/components/content/refs/peek";
import { FileKindIcon, RefRow } from "@/components/content/refs/row";
import { count } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { type Item, ItemContext, useLeaving } from "@/hooks/optimistic/item";
import { type Pages, usePages } from "@/hooks/pages";
import { useRemembered } from "@/hooks/remembered";
import { useSettled } from "@/hooks/settled";
import { toast } from "@/toasts";

/** How long typing must pause before the search is asked of the native side, in milliseconds. */
const SETTLE_MS = 300;

/**
 * What the refs change with: "refs" themselves; "content-tags", whose names each shows;
 * "assets", the library's files a file ref is, whose name, type and size it shows.
 */
const REF_TOPICS: readonly Topic[] = ["refs", "content-tags", "assets"];

/** The kind tabs, in their order: every kind (null), or one. */
const KINDS: {
	/** The kind the tab keeps to; null for every kind. */
	kind: RefKind | null;
	/** The tab's name. */
	label: string;
}[] = [
	{ kind: null, label: "All" },
	{ kind: "linkedin-post", label: "Posts" },
	{ kind: "link", label: "Links" },
	{ kind: "text", label: "Texts" },
	{ kind: "file", label: "Files" },
];

/**
 * The kind tab kept across launches: a kind, or null for all of them; one no longer a kind
 * (0020's "image") opens on all of them.
 */
const KindSchema = z.enum(REF_KINDS).nullable();

/**
 * Content's Refs (docs/content.md, §4.2), as a Linear list view across the panel: what the org
 * saved to learn from for its own posts. Under the bar, the kinds as small tabs (remembered, so
 * the app reopens on the one left), a tag filter and a search; then a row to add a link or a
 * quote, and the refs, the latest saved first, one dense row each under a sticky header for
 * the day they were saved, a page at a time as it scrolls. A row opens the whole ref in a side
 * peek, to tag it, note it, open or remove it, or draft a post from it (the composer, in its
 * place). A file of any kind (an image, a video, a PDF) dropped or pasted anywhere on it is
 * saved as a file ref, which opens for its title, link and source to be written. Posts also
 * come from the leads' activities ("Save as ref") and the extension's panel beside LinkedIn.
 * Claude works the same refs (list_refs, add_refs…).
 *
 *   (All) (Posts) (Links) (Texts) (Files)                   (Any tag ▾) [🔍 Search refs ]
 *   ──────────────────────────────────────────────────────────────────────────────────────
 *   +   Add a link or a quote, or drop a file…
 *   📄  deck.pdf                                                             Uploading…
 *   Today  2
 *   ▣   Stripe's pricing page                                    Stripe's blog    Oct 24
 *   ❝   AI is dead                                                                Oct 24
 *   Last 7 days  1
 *   🔗  Ahmed Ghait — AI Workflow Engineer  I build the produ…  ahmedghait.com   Oct 20
 */
export function Refs() {
	/** The search as typed, and the words asked for once typing pauses. */
	const [typed, setTyped] = useState("");
	const search = useSettled(typed.trim(), SETTLE_MS);
	const [kind, setKind] = useRemembered<RefKind | null>("refs-kind", KindSchema, null);
	const [tag, setTag] = useState<string | null>(null);
	const [opened, setOpened] = useState<string | null>(null);
	/**
	 * A post being drafted from a ref, on its page in the list's place ("Refs" in the bar going
	 * back).
	 */
	const [drafting, setDrafting] = useState<Opening | null>(null);
	const [uploading, setUploading] = useState<Upload[]>([]);
	const [tags] = useCommand(api.contentTags, "", { topics: ["content-tags"] });
	const filter: RefFilter = { kind, tag, search: wordsOf(search) };
	const [loadedRefs, more, reload] = usePages(
		(from) => api.refs(filter, from),
		`${kind}:${tag}:${search}`,
		{ id: idOf, topics: REF_TOPICS },
	);
	/** A ref removed leaves the list at once (hooks/optimistic/item.ts, the peek's Remove). */
	const [refs, itemOf] = useLeaving(loadedRefs, idOf, reload);
	const known = loadedTags(tags);

	/**
	 * Each file dropped or pasted saved in turn, a pending row until the app has it; each saved
	 * opens in the peek as it comes, the last staying open, for the user to write what it is.
	 * One refused (over 100 MB) only goes, its toast saying why.
	 */
	const saveFiles = useCallback(async (files: File[]) => {
		const uploads = files.map((file) => ({ id: crypto.randomUUID(), file }));
		setUploading((pending) => [...pending, ...uploads]);
		for (const upload of uploads) {
			const saved = await safe(api.addFileRef(upload.file));
			setUploading((pending) => pending.filter((each) => each.id !== upload.id));
			if (saved.errored()) toast(saved.error().message);
			else setOpened(saved.unwrap().id);
		}
	}, []);

	/** Closes the peek and opens a post drafted from the ref `saved` in the list's place. */
	function draftFrom(saved: Ref) {
		setOpened(null);
		setDrafting(openNew(seedOfRef(saved)));
	}

	/** A post being drafted from a ref: its page, in the list's place. */
	if (drafting !== null)
		return <Composer key={drafting.key} opening={drafting} onBack={() => setDrafting(null)} />;
	return (
		<FileDrop
			onFiles={saveFiles}
			title="Drop to save as refs"
			note="Files are kept in your library too"
		>
			<div className="flex flex-wrap items-center gap-2 border-hairline border-b px-6 py-2.5">
				<nav aria-label="Kinds of refs" className="flex flex-wrap items-center gap-1">
					{KINDS.map((each) => (
						<Chip
							key={each.label}
							label={each.label}
							active={each.kind === kind}
							onClick={() => setKind(each.kind)}
						/>
					))}
				</nav>
				<div className="ms-auto flex items-center gap-2">
					<TagFilter tags={known} tag={tag} onTag={setTag} />
					<SearchBox label="Search refs" text={typed} onChange={setTyped} />
				</div>
			</div>
			<AddRow />
			{uploading.map((upload) => (
				<Uploading key={upload.id} file={upload.file} />
			))}
			<RefList refs={refs} more={more} filtered={filter} onOpen={setOpened} />
			<Opened
				refs={refs}
				opened={opened}
				itemOf={itemOf}
				tags={known}
				onClose={() => setOpened(null)}
				onDraft={draftFrom}
			/>
		</FileDrop>
	);
}

/** A file being saved, by an id of its own, as two files of one name may be dropped at once. */
type Upload = {
	/** A random id, for its pending row. */
	id: string;
	/** The file dropped or pasted. */
	file: File;
};

/** The words to search for; null for none, which keeps every ref. */
function wordsOf(search: string): string | null {
	if (search === "") return null;
	return search;
}

/** The tags to pick from: none until they load, or if they failed (their toast says why). */
function loadedTags(tags: Loaded<ContentTag[]>): ContentTag[] {
	if (tags.state !== "ready") return [];
	return tags.data;
}

/**
 * The tag filter, as Linear's: any tag, or one; nothing while the org has no tags. Refs' and
 * Assets'.
 */
export function TagFilter({
	tags,
	tag,
	onTag,
}: {
	/** The org's content tags, to pick from. */
	tags: ContentTag[];
	/** The id of the tag picked; null for any. */
	tag: string | null;
	/** Picks another tag, or any (null). */
	onTag: (tag: string | null) => void;
}) {
	if (tags.length === 0) return null;
	const options = [
		{ value: "", label: "Any tag" },
		...tags.map((each) => ({ value: each.id, label: each.name })),
	];
	return (
		<Menu
			aria-label="Tag"
			value={menuValue(tag)}
			options={options}
			onChange={(value) => onTag(tagOf(value))}
		/>
	);
}

/** The menu's value for the tag picked: its id, or "" for any tag. */
function menuValue(tag: string | null): string {
	if (tag === null) return "";
	return tag;
}

/** The tag a menu's value picks: its id, or null for any tag (""). */
function tagOf(value: string): string | null {
	if (value === "") return null;
	return value;
}

/**
 * Finds what a list holds as you type ("Search refs": by every word in their text, title, site,
 * author, note, address or source); asked of the native side once the typing pauses. Refs' and
 * Assets'.
 */
export function SearchBox({
	label,
	text,
	onChange,
}: {
	/** What it searches, as its placeholder and for screen readers: "Search refs". */
	label: string;
	/** What is typed. */
	text: string;
	/** Takes what is typed, at each key. */
	onChange: (text: string) => void;
}) {
	return (
		<div className="relative w-60">
			<Search
				aria-hidden="true"
				className="pointer-events-none absolute start-2.5 top-1/2 size-4 -translate-y-1/2 text-mute"
			/>
			<input
				type="search"
				aria-label={label}
				autoComplete="off"
				value={text}
				onChange={(event) => onChange(event.currentTarget.value)}
				placeholder={label}
				className={`${SEARCH} w-full`}
			/>
		</div>
	);
}

/**
 * The list's first row, quiet, as Leads' "+ Add LinkedIn profiles…": a web address alone saves
 * as a link, which the app reads; anything else as a text (adding.ts). Enter saves (a pasted
 * quote's line breaks become spaces), Escape clears.
 *
 * On Enter the field clears at once and what is being saved shows under it, pulsing, until the
 * app has it (`Pending`): the list then shows it in its place. One that fails goes back into the
 * field, its toast saying why.
 */
function AddRow() {
	const [typed, setTyped] = useState("");
	const [pending, setPending] = useState<string | null>(null);

	/** Saves what was typed, pending under the field until the app has it. */
	async function save() {
		/** Nothing to save (a blank field), or one being saved still: Enter does nothing. */
		const refs = adding(typed);
		if (refs === null || pending !== null) return;

		/** The field clears at once, what was typed pending under it; refused, it comes back. */
		const words = typed;
		setPending(words);
		setTyped("");
		const saved = await toastFailure(api.addRefs(refs));
		setPending(null);
		if (!saved) setTyped(words);
	}

	return (
		<>
			<div className="flex h-11 items-center gap-3 border-hairline border-b px-6 text-mute focus-within:bg-hairline-soft hover:bg-hairline-soft">
				<Plus aria-hidden="true" className="size-4 shrink-0" />
				<GrowingText
					value={typed}
					onChange={setTyped}
					label="Add a ref: a web address, or a quote"
					placeholder="Add a link or a quote, or drop a file…"
					singleLine
					onSubmit={save}
					onCancel={() => setTyped("")}
					className="text-body-md text-ink"
				/>
			</div>
			<Pending words={pending} />
		</>
	);
}

/**
 * What is being saved, as a row of the list, pulsing until the app has it: its kind's icon,
 * what was typed, and what the app is doing, reading a link's page or saving a text.
 *
 *   🔗  hendibrahim.org                                   Reading the page…
 */
function Pending({ words }: { words: string | null }) {
	if (words === null) return null;
	const link = adding(words)?.links.length !== 0;
	return <PendingRow icon={<PendingIcon link={link} />} name={words} doing={doingOf(link)} />;
}

/** What the app does with what was typed: reads a link's page, or saves a text. */
function doingOf(link: boolean): string {
	if (link) return "Reading the page…";
	return "Saving…";
}

/** The icon of what is being saved: a link's, or a quote's. */
function PendingIcon({ link }: { link: boolean }) {
	if (link) return <Link2 aria-hidden="true" className="size-4 shrink-0 text-faint" />;
	return <Quote aria-hidden="true" className="size-4 shrink-0 text-faint" />;
}

/**
 * A file being saved, as a row of the list, pulsing until the app has it, with the icon of its
 * kind by its type (an image, a video, any other file).
 *
 *   📄  deck.pdf                                           Uploading…
 */
function Uploading({ file }: { file: File }) {
	return (
		<PendingRow
			icon={<FileKindIcon mime={file.type} className="size-4 shrink-0 text-faint" />}
			name={file.name}
			doing="Uploading…"
		/>
	);
}

/** A row of what is being saved, pulsing: its icon, its name, what the app is doing. */
function PendingRow({ icon, name, doing }: { icon: ReactNode; name: string; doing: string }) {
	return (
		<div
			role="status"
			className="flex h-11 animate-pulse items-center gap-3 border-hairline border-b px-6 text-body-md"
		>
			{icon}
			<span dir="auto" className="min-w-0 flex-1 truncate text-mute">
				{name}
			</span>
			<span className="shrink-0 text-body-sm text-faint">{doing}</span>
		</div>
	);
}

/**
 * The refs loaded so far, under the header of the day each was saved, the next page asked for
 * as the list scrolls near its end; its shape while the first page loads, or why there is none.
 */
function RefList({
	refs,
	more,
	filtered,
	onOpen,
}: {
	/** The refs, as shown. */
	refs: Loaded<Pages<Ref>>;
	/** Asks for the page from the ref `from` on. */
	more: (from: string) => void;
	/** What the list is kept to, which says why it is empty. */
	filtered: RefFilter;
	/** Opens a ref in the side peek. */
	onOpen: (id: string) => void;
}) {
	if (refs.state === "loading") return <Loading />;
	if (refs.state === "failed") return <Unavailable what="your refs" />;
	if (refs.data.items.length === 0) return <Empty filtered={filtered} />;
	return (
		<>
			{groupsOf(refs.data.items, new Date()).map((group) => (
				<DayGroup key={group.label} group={group} onOpen={onOpen} />
			))}
			<More next={refs.data.next} onMore={more}>
				<RowSkeleton />
			</More>
		</>
	);
}

/**
 * One day's refs under their header, Linear's group row, which stays at the top as they scroll
 * under it: the day, and how many of its refs are loaded.
 *
 *   Today  2
 */
function DayGroup({ group, onOpen }: { group: Group<Ref>; onOpen: (id: string) => void }) {
	return (
		<section aria-label={group.label}>
			<h2 className="sticky top-0 z-10 flex h-9 items-center gap-2 border-hairline border-b bg-hairline-soft px-6">
				<span className="text-label-sm text-ink">{group.label}</span>
				<span className="text-body-sm text-mute tabular-nums">{count(group.refs.length)}</span>
			</h2>
			<ul className="divide-y divide-hairline border-hairline border-b">
				{group.refs.map((saved) => (
					<RefRow key={saved.id} saved={saved} onOpen={() => onOpen(saved.id)} />
				))}
			</ul>
		</section>
	);
}

/**
 * The ref open in its side peek, as the list last loaded it; nothing once it is gone (removed,
 * or filtered out). `itemOf` is what its actions do to it in the list (hooks/optimistic/item.ts).
 */
function Opened({
	refs,
	opened,
	itemOf,
	tags,
	onClose,
	onDraft,
}: {
	/** The refs, as shown. */
	refs: Loaded<Pages<Ref>>;
	/** The id of the ref open; null for none. */
	opened: string | null;
	/** What a ref's actions do to it in the list. */
	itemOf: (id: string) => Item;
	/** The org's content tags. */
	tags: ContentTag[];
	/** Closes the peek. */
	onClose: () => void;
	/** Drafts a post from the ref. */
	onDraft: (saved: Ref) => void;
}) {
	if (opened === null || refs.state !== "ready") return null;
	const saved = refs.data.items.find((each) => each.id === opened);
	if (saved === undefined) return null;
	return (
		<ItemContext value={itemOf(saved.id)}>
			<RefPeek
				key={saved.id}
				saved={saved}
				tags={tags}
				onClose={onClose}
				onDraft={() => onDraft(saved)}
			/>
		</ItemContext>
	);
}

/** A ref's id in the list. */
function idOf(saved: Ref): string {
	return saved.id;
}

/**
 * No ref to show, under the add row: Linear's empty screen, the pinboard and what to do, in the
 * middle of the rest of the panel, whatever the tab (the add row above is the way to start; files
 * drop anywhere). What it says follows what is asked (`emptyOf`).
 *
 *   ┌──────────┐
 *   │ ▭•  ▭•   │
 *   │   ▭•     │
 *   └──────────┘
 *   No links yet
 *   Paste a link in the row above to save it.
 */
function Empty({ filtered }: { filtered: RefFilter }) {
	const says = emptyOf(filtered);
	return <EmptyState art={<PinboardArt />} title={says.title} text={says.text} />;
}

/** What an empty list says. */
type EmptyText = {
	/** Its title: "No links yet". */
	title: string;
	/** What to do: "Paste a link in the row above to save it." */
	text: string;
};

/**
 * What an empty list says, by what is asked:
 *
 * | kind  | tag or search | says                                              |
 * | ----- | ------------- | ------------------------------------------------- |
 * | any   | either        | No refs match · Try other words, or another …     |
 * | all   | neither       | No refs yet · Save what you learn from …          |
 * | Links | neither       | No links yet · Paste a link in the row above …    |
 */
function emptyOf({ kind, tag, search }: RefFilter): EmptyText {
	if (tag !== null || search !== null) return NO_MATCH;
	if (kind !== null) return EMPTY_BY_KIND[kind];
	return NO_REFS;
}

/** What the list says with a tag or words asked and no ref matching them. */
const NO_MATCH: EmptyText = {
	title: "No refs match",
	text: "Try other words, or another kind or tag.",
};

/** What the list says with no ref saved at all: every way to save one. */
const NO_REFS: EmptyText = {
	title: "No refs yet",
	text: "Save what you learn from for your posts: add a link or a quote above, drop a file anywhere here, save a lead's post from its activity, or save posts from the Xsocial extension beside LinkedIn.",
};

/** What a kind's tab says with none of that kind saved: where such refs come from. */
const EMPTY_BY_KIND: Record<RefKind, EmptyText> = {
	"linkedin-post": {
		title: "No posts yet",
		text: "Save a lead's post from its activity, or posts from the Xsocial extension beside LinkedIn.",
	},
	link: { title: "No links yet", text: "Paste a link in the row above to save it." },
	text: { title: "No texts yet", text: "Write or paste a quote in the row above to save it." },
	file: {
		title: "No files yet",
		text: "Drop an image, a video or a PDF anywhere here to save it.",
	},
};

/** A few rows' shape while they load. */
function Loading() {
	return (
		<div className="divide-y divide-hairline">
			<span className="sr-only">Loading your refs</span>
			<RowSkeleton />
			<RowSkeleton />
			<RowSkeleton />
		</div>
	);
}

/** A ref's row's shape while it loads: its icon, title, site and date. */
function RowSkeleton() {
	return (
		<div className="flex h-11 items-center gap-3 px-6">
			<Skeleton className="size-4" />
			<Skeleton className="h-4 w-1/3" />
			<Skeleton className="h-4 w-1/4" />
			<Skeleton className="ms-auto h-4 w-16" />
		</div>
	);
}
