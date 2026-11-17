import { Chip, EmptyState, More, Skeleton } from "@xsocial/ui";
import { useState } from "react";
import { z } from "zod";

import {
	ASSET_KINDS,
	type Asset,
	type AssetFilter,
	type AssetKind,
	api,
	type ContentTag,
} from "@/api";
import type { Topic } from "@/changes";
import { Unavailable } from "@/components/common/unavailable";
import { AssetRow, altOf } from "@/components/content/assets/row";
import { PinboardArt } from "@/components/content/refs/art";
import { type Group, groupsOf } from "@/components/content/refs/groups";
import { FileViewer } from "@/components/content/refs/preview";
import { SearchBox, TagFilter } from "@/components/content/refs/refs";
import { count } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { type Item, ItemContext, useLeaving } from "@/hooks/optimistic/item";
import { type Pages, usePages } from "@/hooks/pages";
import { useRemembered } from "@/hooks/remembered";
import { useSettled } from "@/hooks/settled";

/** How long typing must pause before the search is asked of the native side, in milliseconds. */
const SETTLE_MS = 300;

/**
 * What the library's files change with: "assets" themselves; "content-tags", whose names each
 * shows; "publications" and "refs", as a file put in a post or made a ref's is in use, and can't
 * be deleted, until it is taken out of them.
 */
const ASSET_TOPICS: readonly Topic[] = ["assets", "content-tags", "publications", "refs"];

/** The kind tabs, in their order: every kind (null), or one. */
const KINDS: {
	/** The kind the tab keeps to; null for every kind. */
	kind: AssetKind | null;
	/** The tab's name. */
	label: string;
}[] = [
	{ kind: null, label: "All" },
	{ kind: "image", label: "Images" },
	{ kind: "video", label: "Videos" },
	{ kind: "file", label: "Files" },
];

/** The kind tab kept across launches: a kind, or null for all of them. */
const KindSchema = z.enum(ASSET_KINDS).nullable();

/**
 * Content's Assets, as a Linear list view across the panel: the org's library, the images,
 * videos and files its ideas, drafts and refs put in, to look through, tag and clean up. Under
 * the bar, the kinds as small tabs (remembered), a tag filter and a search (by name, note or alt
 * text); then the files, the latest added first, one dense row each under a sticky header for
 * the day they were added, a page at a time as it scrolls. A row looks at its file whole; its
 * tag button and "…" (Preview, Download, Delete) show as it is hovered. A file something holds
 * (a published post, a post on Publora, a ref) can't be deleted, its Delete saying why. Files
 * come in where they are used: an idea's editor, a draft's files, a ref.
 *
 *   (All) (Images) (Videos) (Files)                         (Any tag ▾) [🔍 Search assets ]
 *   ──────────────────────────────────────────────────────────────────────────────────────
 *   Today  2
 *   ▣  offsite.png  The 2026 offsite        (Hiring)  Content         48 KB  Oct 26  🏷 …
 *   📄  brand-guide.pdf                                Design system  2.4 MB  Oct 26
 *   Last 7 days  1
 *   🎞  launch.mp4                                     Content        18 MB  Oct 21
 */
export function Assets() {
	/** The search as typed, and the words asked for once typing pauses. */
	const [typed, setTyped] = useState("");
	const search = useSettled(typed.trim(), SETTLE_MS);
	const [kind, setKind] = useRemembered<AssetKind | null>("assets-kind", KindSchema, null);
	const [tag, setTag] = useState<string | null>(null);
	const [previewing, setPreviewing] = useState<string | null>(null);
	const [tags] = useCommand(api.contentTags, "", { topics: ["content-tags"] });
	const filter: AssetFilter = { kind, purpose: null, shipped: null, tag, search: wordsOf(search) };
	const [loadedAssets, more, reload] = usePages(
		(from) => api.assets(filter, from),
		`${kind}:${tag}:${search}`,
		{ id: idOf, topics: ASSET_TOPICS },
	);
	/** A file deleted leaves the list at once (hooks/optimistic/item.ts, the row's Delete). */
	const [assets, itemOf] = useLeaving(loadedAssets, idOf, reload);
	const known = loadedTags(tags);
	return (
		<>
			<div className="flex flex-wrap items-center gap-2 border-hairline border-b px-6 py-2.5">
				<nav aria-label="Kinds of assets" className="flex flex-wrap items-center gap-1">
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
					<SearchBox label="Search assets" text={typed} onChange={setTyped} />
				</div>
			</div>
			<AssetList
				assets={assets}
				more={more}
				filtered={filter}
				tags={known}
				itemOf={itemOf}
				onPreview={setPreviewing}
			/>
			<Previewing assets={assets} id={previewing} onClose={() => setPreviewing(null)} />
		</>
	);
}

/** The words to search for; null for none, which keeps every asset. */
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
 * The files loaded so far, under the header of the day each was added, the next page asked for
 * as the list scrolls near its end; its shape while the first page loads, or why there is none.
 */
function AssetList({
	assets,
	more,
	filtered,
	tags,
	itemOf,
	onPreview,
}: {
	/** The files, as shown. */
	assets: Loaded<Pages<Asset>>;
	/** Asks for the page from the file `from` on. */
	more: (from: string) => void;
	/** What the list is kept to, which says why it is empty. */
	filtered: AssetFilter;
	/** The org's content tags. */
	tags: ContentTag[];
	/** What a file's actions do to it in the list. */
	itemOf: (id: string) => Item;
	/** Looks at a file whole. */
	onPreview: (id: string) => void;
}) {
	if (assets.state === "loading") return <Loading />;
	if (assets.state === "failed") return <Unavailable what="your library" />;
	if (assets.data.items.length === 0) return <Empty filtered={filtered} />;
	return (
		<>
			{groupsOf(assets.data.items, new Date()).map((group) => (
				<DayGroup
					key={group.label}
					group={group}
					tags={tags}
					itemOf={itemOf}
					onPreview={onPreview}
				/>
			))}
			<More next={assets.data.next} onMore={more}>
				<RowSkeleton />
			</More>
		</>
	);
}

/**
 * One day's files under their header, Linear's group row, which stays at the top as they scroll
 * under it: the day, and how many of its files are loaded.
 *
 *   Today  2
 */
function DayGroup({
	group,
	tags,
	itemOf,
	onPreview,
}: {
	/** The day's files, and its name. */
	group: Group<Asset>;
	/** The org's content tags. */
	tags: ContentTag[];
	/** What a file's actions do to it in the list. */
	itemOf: (id: string) => Item;
	/** Looks at a file whole. */
	onPreview: (id: string) => void;
}) {
	return (
		<section aria-label={group.label}>
			<h2 className="sticky top-0 z-10 flex h-9 items-center gap-2 border-hairline border-b bg-hairline-soft px-6">
				<span className="text-label-sm text-ink">{group.label}</span>
				<span className="text-body-sm text-mute tabular-nums">{count(group.refs.length)}</span>
			</h2>
			<ul className="divide-y divide-hairline border-hairline border-b">
				{group.refs.map((asset) => (
					<Row
						key={asset.id}
						asset={asset}
						tags={tags}
						item={itemOf(asset.id)}
						onPreview={() => onPreview(asset.id)}
					/>
				))}
			</ul>
		</section>
	);
}

/** One file's row, its actions acting on it in the list (`item`, hooks/optimistic/item.ts). */
function Row({
	asset,
	tags,
	item,
	onPreview,
}: {
	/** The file it shows. */
	asset: Asset;
	/** The org's content tags. */
	tags: ContentTag[];
	/** What its actions do to it in the list. */
	item: Item;
	/** Looks at the file whole. */
	onPreview: () => void;
}) {
	return (
		<ItemContext value={item}>
			<AssetRow asset={asset} tags={tags} onPreview={onPreview} />
		</ItemContext>
	);
}

/** A file's id in the list. */
function idOf(asset: Asset): string {
	return asset.id;
}

/**
 * The file being looked at whole, as the list last loaded it; nothing once it is gone (deleted,
 * or filtered out).
 */
function Previewing({
	assets,
	id,
	onClose,
}: {
	/** The files, as shown. */
	assets: Loaded<Pages<Asset>>;
	/** The id of the file looked at; null for none. */
	id: string | null;
	/** Stops looking at it. */
	onClose: () => void;
}) {
	if (id === null || assets.state !== "ready") return null;
	const asset = assets.data.items.find((each) => each.id === id);
	if (asset === undefined) return null;
	return (
		<FileViewer
			assetId={asset.id}
			file={asset}
			alt={altOf(asset)}
			open
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
		/>
	);
}

/**
 * No file to show: Linear's empty screen, in the middle of the panel; what it says follows what
 * is asked (`emptyOf`).
 */
function Empty({ filtered }: { filtered: AssetFilter }) {
	const says = emptyOf(filtered);
	return <EmptyState art={<PinboardArt />} title={says.title} text={says.text} />;
}

/** What an empty list says. */
type EmptyText = {
	/** Its title: "No images yet". */
	title: string;
	/** What to do, or where files come from. */
	text: string;
};

/**
 * What an empty list says, by what is asked:
 *
 * | kind, tag or search | says                                                         |
 * | ------------------- | ------------------------------------------------------------ |
 * | a tag or a search   | No assets match · Try other words, or another kind or tag.   |
 * | Images              | No images yet · They come in from your ideas, drafts and refs. |
 * | none                | Your library is empty · Files come in as you use them: …     |
 */
function emptyOf({ kind, tag, search }: AssetFilter): EmptyText {
	if (tag !== null || search !== null) return NO_MATCH;
	if (kind !== null) return noneOfKind(kind);
	return EMPTY_LIBRARY;
}

/** What a kind's tab says with none of that kind in the library: "No videos yet". */
function noneOfKind(kind: AssetKind): EmptyText {
	return {
		title: `No ${NAME_BY_KIND[kind]} yet`,
		text: "They come in from your ideas, drafts and refs.",
	};
}

/** What the list says with a tag or words asked and no file matching them. */
const NO_MATCH: EmptyText = {
	title: "No assets match",
	text: "Try other words, or another kind or tag.",
};

/** What the list says with no file in the library at all: how files come in. */
const EMPTY_LIBRARY: EmptyText = {
	title: "Your library is empty",
	text: "Files come in as you use them: put an image in an idea or a draft, or drop a file on Refs.",
};

/** A kind's name, as an empty tab says it: "No videos yet". */
const NAME_BY_KIND: Record<AssetKind, string> = {
	image: "images",
	video: "videos",
	file: "files",
};

/** A few rows' shape while they load. */
function Loading() {
	return (
		<div className="divide-y divide-hairline">
			<span className="sr-only">Loading your library</span>
			<RowSkeleton />
			<RowSkeleton />
			<RowSkeleton />
		</div>
	);
}

/** A file's row's shape while it loads: its picture, name, purpose and size. */
function RowSkeleton() {
	return (
		<div className="flex h-11 items-center gap-3 px-6">
			<Skeleton className="size-5" />
			<Skeleton className="h-4 w-1/3" />
			<Skeleton className="ms-auto h-4 w-24" />
			<Skeleton className="h-4 w-12" />
		</div>
	);
}
