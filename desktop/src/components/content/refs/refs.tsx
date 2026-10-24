import { GrowingText, Menu, More, Skeleton } from "@xsocial/ui";
import { Bookmark, Link2, Plus, Quote, Search } from "lucide-react";
import { useState } from "react";

import { api, attempt, type ContentTag, type Ref, type RefFilter, type RefKind } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { adding } from "@/components/content/refs/adding";
import { RefPeek } from "@/components/content/refs/peek";
import { RefRow } from "@/components/content/refs/row";
import { type Loaded, useCommand } from "@/hooks/command";
import { type Pages, usePages } from "@/hooks/pages";
import { useSettled } from "@/hooks/settled";

// How long typing must pause before the search is asked of the native side.
const SETTLE_MS = 300;

// The kind menu's options: every kind, or one.
const KINDS = [
	{ value: "all", label: "All refs" },
	{ value: "linkedin-post", label: "Posts" },
	{ value: "link", label: "Links" },
	{ value: "text", label: "Texts" },
] as const;

// Content's Refs section (docs/content.md, §4.2), as a Linear list view: what the org saved to
// learn from for its own posts, the latest saved first, one dense row each, a page at a time as
// it scrolls; a row opens the whole ref in a side peek, to tag it, note it, open or remove it.
// Its first row adds one: a web address (the app reads its page) or a quote. Posts also come
// from the leads' activities ("Save as ref") and the extension's panel beside LinkedIn. Claude
// works the same refs (list_refs, add_refs…).
//
//   (All refs ▾) (Any tag ▾)                         [🔍 Search refs ]
//   ─────────────────────────────────────────────────────────────────
//   +   Add a link or a quote…
//   in  Jane Doe  One thing product marketing…  (Hiring)  LinkedIn  2 days ago
//   🔗  Hiring at Acme  How we hire, and why…             acme.com  5 days ago
export function Refs() {
	const [typed, setTyped] = useState("");
	const search = useSettled(typed.trim(), SETTLE_MS);
	const [kind, setKind] = useState<RefKind | null>(null);
	const [tag, setTag] = useState<string | null>(null);
	const [opened, setOpened] = useState<string | null>(null);
	const [tags] = useCommand(api.contentTags);
	const filter: RefFilter = { kind, tag, search: wordsOf(search) };
	const [refs, more] = usePages(
		(from) => api.refs(filter, from),
		`${kind}:${tag}:${search}`,
		(saved) => saved.id,
	);
	const known = loadedTags(tags);
	return (
		<div className="flex flex-col gap-3">
			<div className="flex items-center gap-2">
				<Menu
					aria-label="Kind of refs"
					value={chosen(kind, "all")}
					options={KINDS}
					onChange={(value) => setKind(kindOf(value))}
				/>
				<TagFilter tags={known} tag={tag} onTag={setTag} />
				<SearchBox text={typed} onChange={setTyped} />
			</div>
			<div className="border-hairline border-t">
				<AddRow />
				<RefList refs={refs} more={more} filtered={filter} onOpen={setOpened} />
			</div>
			<Opened refs={refs} opened={opened} tags={known} onClose={() => setOpened(null)} />
		</div>
	);
}

// A menu's value for what is chosen: its own, or the option standing for none ("All refs",
// "Any tag").
function chosen(value: string | null, none: string): string {
	if (value === null) return none;
	return value;
}

// The kind a menu's value keeps; null for every kind.
function kindOf(value: string): RefKind | null {
	const found = KINDS.find((each) => each.value === value);
	if (found === undefined || found.value === "all") return null;
	return found.value;
}

// The words to search for; null for none, which keeps every ref.
function wordsOf(search: string): string | null {
	if (search === "") return null;
	return search;
}

// The tags to pick from: none until they load, or if they failed (their toast says why).
function loadedTags(tags: Loaded<ContentTag[]>): ContentTag[] {
	if (tags.state !== "ready") return [];
	return tags.data;
}

// The tag menu: any tag, or one; nothing while the org has no tags.
function TagFilter({
	tags,
	tag,
	onTag,
}: {
	tags: ContentTag[];
	tag: string | null;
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
			value={chosen(tag, "")}
			options={options}
			onChange={(value) => onTag(value === "" ? null : value)}
		/>
	);
}

// Finds refs as you type, by every word in their text, title, site, author, note or address.
function SearchBox({ text, onChange }: { text: string; onChange: (text: string) => void }) {
	return (
		<div className="relative ms-auto w-60">
			<Search
				aria-hidden="true"
				className="pointer-events-none absolute start-2.5 top-1/2 size-4 -translate-y-1/2 text-mute"
			/>
			<input
				type="search"
				aria-label="Search refs"
				autoComplete="off"
				value={text}
				onChange={(event) => onChange(event.currentTarget.value)}
				placeholder="Search refs"
				className="h-8 w-full rounded-sm border border-hairline bg-transparent ps-8 pe-2 text-body-md text-ink placeholder:text-faint focus:border-mute focus:outline-none"
			/>
		</div>
	);
}

// The list's first row, quiet, as the Ideas board's "+ New group…": a web address alone saves
// as a link, which the app reads; anything else as a text (adding.ts). Enter saves (a pasted
// quote's line breaks become spaces), Escape clears.
//
// On Enter the field clears at once and what is being saved shows under it, pulsing, until the
// app has it (`Pending`): the list then shows it in its place. One that fails goes back into the
// field, its toast saying why.
function AddRow() {
	const [typed, setTyped] = useState("");
	const [pending, setPending] = useState<string | null>(null);

	async function save() {
		const refs = adding(typed);
		if (refs === null || pending !== null) return;
		const words = typed;
		setPending(words);
		setTyped("");
		const saved = await attempt(() => api.addRefs(refs));
		setPending(null);
		if (!saved) setTyped(words);
	}

	return (
		<>
			<div className="flex h-11 items-center gap-3 border-hairline border-b px-3 text-mute focus-within:bg-hairline-soft hover:bg-hairline-soft">
				<Plus aria-hidden="true" className="size-4 shrink-0" />
				<GrowingText
					value={typed}
					onChange={setTyped}
					label="Add a ref: a web address, or a quote"
					placeholder="Add a link or a quote…"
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

// What is being saved, as a row of the list, pulsing until the app has it: its kind's icon,
// what was typed, and what the app is doing, reading a link's page or saving a text.
//
//   🔗  hendibrahim.org                                   Reading the page…
function Pending({ words }: { words: string | null }) {
	if (words === null) return null;
	const link = adding(words)?.links.length !== 0;
	return (
		<div
			role="status"
			className="flex h-11 animate-pulse items-center gap-3 border-hairline border-b px-3 text-body-md"
		>
			<PendingIcon link={link} />
			<span dir="auto" className="min-w-0 flex-1 truncate text-mute">
				{words}
			</span>
			<span className="shrink-0 text-body-sm text-faint">{doing(link)}</span>
		</div>
	);
}

function PendingIcon({ link }: { link: boolean }) {
	if (link) return <Link2 aria-hidden="true" className="size-4 shrink-0 text-faint" />;
	return <Quote aria-hidden="true" className="size-4 shrink-0 text-faint" />;
}

function doing(link: boolean): string {
	if (link) return "Reading the page…";
	return "Saving…";
}

function RefList({
	refs,
	more,
	filtered,
	onOpen,
}: {
	refs: Loaded<Pages<Ref>>;
	more: (from: string) => void;
	filtered: RefFilter;
	onOpen: (id: string) => void;
}) {
	if (refs.state === "loading") return <Loading />;
	if (refs.state === "failed") return <Unavailable what="your refs" />;
	if (refs.data.items.length === 0) return <Empty filtered={filtered} />;
	const now = Date.now();
	return (
		<>
			<ul className="divide-y divide-hairline">
				{refs.data.items.map((saved) => (
					<RefRow key={saved.id} saved={saved} now={now} onOpen={() => onOpen(saved.id)} />
				))}
			</ul>
			<More next={refs.data.next} onMore={more}>
				<RowSkeleton />
			</More>
		</>
	);
}

// The ref open in its side peek, as the list last loaded it; nothing once it is gone (removed,
// or filtered out).
function Opened({
	refs,
	opened,
	tags,
	onClose,
}: {
	refs: Loaded<Pages<Ref>>;
	opened: string | null;
	tags: ContentTag[];
	onClose: () => void;
}) {
	if (opened === null || refs.state !== "ready") return null;
	const saved = refs.data.items.find((each) => each.id === opened);
	if (saved === undefined) return null;
	return <RefPeek key={saved.id} saved={saved} tags={tags} onClose={onClose} />;
}

// No ref to show, quietly, in the list: where they come from, or that none matches.
//
//          🔖
//       No refs yet
//   Add a link or a quote above, …
function Empty({ filtered }: { filtered: RefFilter }) {
	const { kind, tag, search } = filtered;
	if (kind !== null || tag !== null || search !== null) {
		return <Quiet title="No refs match" text="Try other words, or another kind or tag." />;
	}
	return (
		<Quiet
			title="No refs yet"
			text="Add a link or a quote above, save a lead's post from its activity, or save posts from the Xsocial extension beside LinkedIn."
		/>
	);
}

function Quiet({ title, text }: { title: string; text: string }) {
	return (
		<div className="flex flex-col items-center gap-1 px-6 py-14 text-center">
			<Bookmark aria-hidden="true" className="mb-2 size-5 text-faint" />
			<p className="text-label-sm text-ink">{title}</p>
			<p className="max-w-sm text-body-sm text-mute">{text}</p>
		</div>
	);
}

// A few rows' shape while they load.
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

function RowSkeleton() {
	return (
		<div className="flex h-11 items-center gap-3 px-3">
			<Skeleton className="size-4" />
			<Skeleton className="h-4 w-1/3" />
			<Skeleton className="h-4 w-1/4" />
			<Skeleton className="ms-auto h-4 w-16" />
		</div>
	);
}
