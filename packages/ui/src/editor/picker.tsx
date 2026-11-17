import { Popover as Base } from "@base-ui/react/popover";
import { cx } from "class-variance-authority";
import { FileText, ImageUp, Search } from "lucide-react";
import {
	type KeyboardEvent,
	type ReactNode,
	type RefObject,
	useEffect,
	useRef,
	useState,
} from "react";

import type { Loaded } from "@/agent/source";
import { altOf, type Embed, type Kind, type Library } from "@/editor/embed";
import { More } from "@/more";
import { type Pages, usePages } from "@/pages";
import { Skeleton } from "@/skeleton";

// How long after the last keystroke the search runs.
const SEARCH_MS = 200;

// The grid's columns, which ↑ and ↓ move across.
const COLUMNS = 3;

// The picker's filters, by kind: its label, and the kind it keeps (any for null).
const FILTERS: { label: string; kind: Kind | null }[] = [
	{ label: "All", kind: null },
	{ label: "Images", kind: "image" },
	{ label: "Videos", kind: "video" },
	{ label: "Files", kind: "file" },
];

// The org's library, to embed one of its assets in the text: what "/" → "Image or video" (or
// "File") opens; the desktop's post composer opens it too, from its "Add files", under that
// button (`anchor`), to put files in a post. A search over it (each word in the name, note or alt text), a filter by kind,
// the latest added first, as a grid of what each shows (an image, a video's first frame, a
// file's type), loaded a page at a time as it scrolls; at its foot, a file from the computer
// instead, added to the library and embedded at once.
//
//   ┌────────────────────────────────────────────┐
//   │ 🔍 team photo                               │
//   │ (All) Images  Videos  Files                │
//   ├────────────────────────────────────────────┤
//   │ ┌────────┐ ┌────────┐ ┌────────┐           │
//   │ │ image  │ │ video  │ │  PDF   │           │
//   │ └────────┘ └────────┘ └────────┘           │
//   │ team.png   launch.mp4 deck.pdf             │
//   ├────────────────────────────────────────────┤
//   │ ⬆ Upload from computer                     │
//   └────────────────────────────────────────────┘
//
// It opens inline, Notion-style: under the line the slash was typed on (`anchor`), flipping above
// it near the window's foot, over the scrim, which dims everything else so it never blends into
// the page under it (a side peek is the very grey it is, in dark mode).
//
// Typed in, Enter picks the first asset and ↓ moves into the grid, where the arrows move between
// assets and Enter or a click picks one; ↑ from the first row goes back to the search. Escape or
// a press on the scrim closes it, embedding nothing. The scrim's press stays its own: what holds
// the editor (a side peek, which a press outside closes) never hears it.
export function Picker({
	library,
	kind,
	anchor,
	onPick,
	onClose,
	onChoose,
}: {
	library: Library;
	// The kind it opens on: any (null) for "Image or video", a file for "File".
	kind: Kind | null;
	// Where it opens under, on the screen: the slash's line's box, read again as the page scrolls;
	// or the button that opened it.
	anchor: () => DOMRect;
	onPick: (embeds: Embed[]) => void;
	onClose: () => void;
	/** Takes "Upload from computer" over: the picker closes and the caller uploads. */
	onChoose?: (media: boolean) => void;
}) {
	return (
		<Base.Root
			open
			modal={false}
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
		>
			<Base.Portal>
				<Scrim onPress={onClose} />
				<Base.Positioner
					anchor={{ getBoundingClientRect: anchor }}
					side="bottom"
					align="start"
					sideOffset={6}
					collisionPadding={16}
					className="z-50 outline-none"
				>
					<Base.Popup
						onPointerDown={(event) => event.stopPropagation()}
						className="flex max-h-[min(32rem,var(--available-height))] w-[min(36rem,calc(100vw-2rem))] flex-col overflow-hidden rounded-md border border-hairline bg-canvas-elevated shadow-[0_2px_2px_rgba(0,0,0,0.04),0_16px_32px_-8px_rgba(0,0,0,0.24)] outline-none"
					>
						<Base.Title className="sr-only">Pick from the library</Base.Title>
						<Browser
							library={library}
							opened={kind}
							onPick={onPick}
							onChoose={chooserOf(onChoose, onClose)}
						/>
					</Base.Popup>
				</Base.Positioner>
			</Base.Portal>
		</Base.Root>
	);
}

function chooserOf(
	onChoose: ((media: boolean) => void) | undefined,
	onClose: () => void,
): ((media: boolean) => void) | null {
	if (onChoose === undefined) return null;
	return (media) => {
		onClose();
		onChoose(media);
	};
}

// What dims the window behind the picker, at the scrim's full strength; a press on it closes the
// picker, and only the picker. Hidden from screen readers: Escape closes it for the keyboard.
function Scrim({ onPress }: { onPress: () => void }) {
	return (
		<div
			aria-hidden="true"
			onPointerDown={(event) => {
				event.stopPropagation();
				event.preventDefault();
				onPress();
			}}
			className="fixed inset-0 z-40 bg-scrim"
		/>
	);
}

function Browser({
	library,
	opened,
	onPick,
	onChoose,
}: {
	library: Library;
	opened: Kind | null;
	onPick: (embeds: Embed[]) => void;
	onChoose: ((media: boolean) => void) | null;
}) {
	const [kind, setKind] = useState(opened);
	const [typed, setTyped] = useState("");
	const search = useSettled(typed);
	const [pages, more] = usePages({
		load: (from) => library.browse({ kind, search, from }),
		key: `${kind}:${search}`,
		id: (embed) => embed.id,
		onChange: (changed) => library.onChange(changed),
		report: (message) => library.report(message),
	});
	const grid = useRef<HTMLDivElement>(null);
	const field = useRef<HTMLInputElement>(null);

	function onFieldKey(event: KeyboardEvent<HTMLInputElement>) {
		if (event.key === "Enter") {
			event.preventDefault();
			if (pages.state !== "ready") return;
			const picked = pages.data.items.at(0);
			if (picked !== undefined) onPick([picked]);
		}
		if (event.key === "ArrowDown") {
			event.preventDefault();
			tiles(grid.current).at(0)?.focus();
		}
	}

	return (
		<>
			<div className="flex flex-col gap-2 border-hairline border-b px-4 pt-3 pb-2">
				<label className="flex items-center gap-2">
					<Search aria-hidden="true" className="size-4 shrink-0 text-mute" />
					<input
						ref={field}
						// biome-ignore lint/a11y/noAutofocus: the picker opens to search in.
						autoFocus
						aria-label="Search the library"
						placeholder="Search the library…"
						value={typed}
						onChange={(event) => setTyped(event.target.value)}
						onKeyDown={onFieldKey}
						className="h-8 min-w-0 flex-1 bg-transparent text-body-lg text-ink outline-none placeholder:text-faint"
					/>
				</label>
				<Filters kind={kind} onKind={setKind} />
			</div>
			<Grid grid={grid} field={field}>
				<Assets pages={pages} more={more} search={search} onPick={onPick} />
			</Grid>
			<Upload library={library} kind={kind} onPick={onPick} onChoose={onChoose} />
		</>
	);
}

// The scrolling grid of tiles, whose arrows move between them (`moveAround`).
function Grid({
	grid,
	field,
	children,
}: {
	grid: RefObject<HTMLDivElement | null>;
	field: RefObject<HTMLInputElement | null>;
	children: ReactNode;
}) {
	return (
		// biome-ignore lint/a11y/noStaticElementInteractions: the arrows between its tiles, which are buttons.
		<div
			ref={grid}
			onKeyDown={(event) => moveAround(event, grid.current, field.current)}
			className="min-h-0 flex-1 overflow-y-auto p-4"
		>
			{children}
		</div>
	);
}

// `value`, once it has stayed the same for `SEARCH_MS`: a search run after typing pauses, not
// on each key.
function useSettled(value: string): string {
	const [settled, setSettled] = useState(value);
	useEffect(() => {
		const timer = setTimeout(() => setSettled(value.trim()), SEARCH_MS);
		return () => clearTimeout(timer);
	}, [value]);
	return settled;
}

// The filters by kind, one chosen.
//
//   (All)  Images  Videos  Files
function Filters({ kind, onKind }: { kind: Kind | null; onKind: (kind: Kind | null) => void }) {
	return (
		<div className="flex items-center gap-1">
			{FILTERS.map((filter) => (
				<Filter
					key={filter.label}
					label={filter.label}
					chosen={filter.kind === kind}
					onChoose={() => onKind(filter.kind)}
				/>
			))}
		</div>
	);
}

function Filter({
	label,
	chosen,
	onChoose,
}: {
	label: string;
	chosen: boolean;
	onChoose: () => void;
}) {
	return (
		<button
			type="button"
			aria-pressed={chosen}
			onClick={onChoose}
			className={cx(
				"h-7 cursor-pointer rounded-full px-3 text-label-sm transition-colors",
				chosen ? "bg-hairline-soft text-ink" : "text-mute hover:text-ink",
			)}
		>
			{label}
		</button>
	);
}

function Assets({
	pages,
	more,
	search,
	onPick,
}: {
	pages: Loaded<Pages<Embed>>;
	more: (from: string) => void;
	search: string;
	onPick: (embeds: Embed[]) => void;
}) {
	if (pages.state === "loading") return <Loading />;
	if (pages.state === "failed") return <Empty text="The library can't be reached right now." />;
	if (pages.data.items.length === 0) return <Nothing search={search} />;
	return (
		<>
			<div className="grid grid-cols-3 gap-x-4 gap-y-5">
				{pages.data.items.map((embed) => (
					<Tile key={embed.id} embed={embed} onPick={() => onPick([embed])} />
				))}
			</div>
			<More next={pages.data.next} onMore={more}>
				<Loading />
			</More>
		</>
	);
}

// What the grid says with no asset to show.
function Nothing({ search }: { search: string }) {
	if (search === "") return <Empty text="Nothing here yet: upload a file below." />;
	return <Empty text={`Nothing matches “${search}”.`} />;
}

function Empty({ text }: { text: string }) {
	return <p className="py-10 text-center text-body-md text-mute">{text}</p>;
}

// The grid's shape while it loads: a row of tiles.
function Loading() {
	return (
		<div className="grid grid-cols-3 gap-x-4 gap-y-5 pt-5 first:pt-0">
			<span className="sr-only">Loading the library</span>
			<TileSkeleton />
			<TileSkeleton />
			<TileSkeleton />
		</div>
	);
}

function TileSkeleton() {
	return (
		<div className="flex flex-col gap-2">
			<Skeleton className="aspect-[4/3] w-full rounded-md" />
			<Skeleton className="h-4 w-2/3" />
		</div>
	);
}

// One asset: what it shows, and its name under it.
function Tile({ embed, onPick }: { embed: Embed; onPick: () => void }) {
	return (
		<button
			type="button"
			data-tile=""
			onClick={onPick}
			title={embed.name}
			className="group flex cursor-pointer flex-col gap-2 rounded-md text-start outline-none"
		>
			<div className="aspect-[4/3] w-full overflow-hidden rounded-md border border-hairline bg-canvas transition-colors group-hover:border-mute group-focus-visible:border-link group-focus-visible:outline-2 group-focus-visible:outline-link">
				<Preview embed={embed} />
			</div>
			<span dir="auto" className="truncate text-body-sm text-mute group-hover:text-ink">
				{embed.name}
			</span>
		</button>
	);
}

// What a tile shows of its asset: the image, a video's first frame, a file's type.
function Preview({ embed }: { embed: Embed }) {
	if (embed.kind === "image") return <Thumbnail embed={embed} />;
	if (embed.kind === "video") return <Frame embed={embed} />;
	return <FileType embed={embed} />;
}

// An image, filling its tile, loaded as it scrolls into view.
function Thumbnail({ embed }: { embed: Embed }) {
	return (
		<img
			src={embed.url}
			alt={altOf(embed)}
			loading="lazy"
			draggable={false}
			className="size-full object-cover"
		/>
	);
}

// A video's first frame: loaded only that far (`#t=0.1`, which WebKit needs to draw one), muted.
function Frame({ embed }: { embed: Embed }) {
	return (
		<video
			src={`${embed.url}#t=0.1`}
			preload="metadata"
			muted
			playsInline
			aria-label={altOf(embed)}
			className="size-full bg-ink object-cover"
		/>
	);
}

// A file that isn't an image or a video: an icon and its extension.
function FileType({ embed }: { embed: Embed }) {
	return (
		<div className="flex size-full flex-col items-center justify-center gap-2 text-mute">
			<FileText aria-hidden="true" className="size-8" />
			<span className="font-mono text-body-sm uppercase">{extensionOf(embed.name)}</span>
		</div>
	);
}

// A file name's extension, to say what a file is: "deck.pdf" → "pdf"; "file" for none.
export function extensionOf(name: string): string {
	const dot = name.lastIndexOf(".");
	if (dot <= 0 || dot === name.length - 1) return "file";
	return name.slice(dot + 1);
}

// The picker's foot: a file from the computer instead, for the kind shown (images and videos,
// unless it shows files or every kind), added to the library and embedded; or handed to
// `onChoose`.
function Upload({
	library,
	kind,
	onPick,
	onChoose,
}: {
	library: Library;
	kind: Kind | null;
	onPick: (embeds: Embed[]) => void;
	onChoose: ((media: boolean) => void) | null;
}) {
	const [busy, setBusy] = useState(false);
	const media = kind === "image" || kind === "video";
	async function upload() {
		if (onChoose !== null) return onChoose(media);
		setBusy(true);
		const picked = await library.pick(media);
		setBusy(false);
		if (picked.length > 0) onPick(picked);
	}
	return (
		<button
			type="button"
			onClick={upload}
			disabled={busy}
			className="flex h-12 shrink-0 cursor-pointer items-center gap-2.5 border-hairline border-t px-4 text-start text-label-sm text-mute transition-colors hover:bg-hairline-soft hover:text-ink disabled:cursor-default disabled:opacity-60"
		>
			<ImageUp aria-hidden="true" className="size-4" />
			Upload from computer
		</button>
	);
}

// The tiles in the grid, in order.
function tiles(grid: HTMLElement | null): HTMLElement[] {
	if (grid === null) return [];
	return Array.from(grid.querySelectorAll<HTMLElement>("[data-tile]"));
}

// Moves focus between the grid's tiles with the arrows: ← → one, ↑ ↓ a row; ↑ from the first
// row back to the search.
function moveAround(event: KeyboardEvent, grid: HTMLElement | null, field: HTMLElement | null) {
	const all = tiles(grid);
	const focused = document.activeElement;
	if (!(focused instanceof HTMLElement)) return;
	const at = all.indexOf(focused);
	if (at < 0) return;
	const step = STEPS.get(event.key);
	if (step === undefined) return;
	event.preventDefault();
	const next = at + step;
	if (next < 0 && event.key === "ArrowUp") return field?.focus();
	all.at(Math.min(Math.max(next, 0), all.length - 1))?.focus();
}

// How far each arrow moves, in tiles.
const STEPS = new Map([
	["ArrowLeft", -1],
	["ArrowRight", 1],
	["ArrowUp", -COLUMNS],
	["ArrowDown", COLUMNS],
]);
