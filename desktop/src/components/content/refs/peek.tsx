import { type ContentTagId, type RefId, RefSchema } from "@xsocial/common";
import {
	Button,
	Clamped,
	IconButton,
	MarkdownEditor,
	PostCard,
	quoteSource,
	SidePeek,
} from "@xsocial/ui";
import { ExternalLink, FilePen, Maximize2, Trash2 } from "lucide-react";
import { startTransition, useState } from "react";

import { api, assetUrl, type ContentTag, type Ref, toastFailure } from "@/api";
import { Viewers } from "@/components/common/viewers";
import { FileShown } from "@/components/content/refs/file";
import { DownloadButton, FilePreview } from "@/components/content/refs/preview";
import { fromOf, hostOf, titleOf } from "@/components/content/refs/row";
import { TagLabel, TagMenu } from "@/components/content/tags";
import { useAutosave } from "@/hooks/autosave";
import { useFrame } from "@/hooks/frame";
import { useItem } from "@/hooks/optimistic/item";
import { useFresh } from "@/live/fresh";
import { useLive } from "@/live/item";
import { fillText, type LiveText, PAGE, useLiveText } from "@/live/text";

/** How many lines of a link's description show before the rest is clamped off. */
const DESCRIBED_LINES = 6;

/**
 * A ref opened in its side peek: in its bar, its tags, "Draft a post" (drawn
 * from it, in the composer), Open and Remove (and a file's Preview and Download); below, all of
 * it, by its kind, and its note.
 *
 *   ┌──────────────────────────────────────────────────────────┐
 *   │ (Hiring) 🏷    (✎ Draft a post) [⤢] [⤓] [↗] [🗑] [×]      │
 *   ├──────────────────────────────────────────────────────────┤
 *   │ a post as LinkedIn showed it, a link's preview,          │
 *   │ a quote, or a file (an image, a video, a PDF)            │
 *   │ with its title, link and source to write                 │
 *   │ ──────────────────────────────────────────────────────── │
 *   │ Open with a question, like this.   ← the note, written   │
 *   │                                      freely              │
 *   └──────────────────────────────────────────────────────────┘
 *
 * A file opens whole over the window (`FilePreview`) from Preview, or a click on it. It shows the
 * ref as the list last loaded it, so a change (a tag, a note, a file's title) shows as the list
 * reloads.
 *
 * Written live by everyone with it open (live/): its note shared as it is typed, and its tags
 * as each tagging's answer comes back (live/fresh.ts), in one room for the ref.
 */
export function RefPeek({
	saved: loaded,
	tags,
	onClose,
	onDraft,
}: {
	/** The ref, as the list last loaded it. */
	saved: Ref;
	/** The org's content tags, to tag it with. */
	tags: ContentTag[];
	/** Closes the peek. */
	onClose: () => void;
	/** Drafts a post drawn from the ref, on a draft's page in the list's place. */
	onDraft: () => void;
}) {
	/** The ref's room, its note filled in by the first to open it. */
	const live = useLive({ kind: "ref", id: loaded.id }, (doc) => {
		fillText(doc, PAGE, "page", textOf(loaded.note));
	});
	const [saved, answered] = useFresh(live, loaded, RefSchema);
	const note = useLiveText(live, { part: PAGE, format: "page", saved: textOf(saved.note) });

	/** Tags the ref with all of `tagIds`, sharing the answer with everyone in the room. */
	const tag = async (tagIds: ContentTagId[]) =>
		answered(await api.tagRef({ id: saved.id, tagIds }));
	const frame = useFrame();
	const [previewing, setPreviewing] = useState(false);
	const preview = () => setPreviewing(true);
	return (
		<SidePeek
			open
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
			title={titleOf(saved)}
			container={frame.panel}
			actions={
				<Bar
					saved={saved}
					tags={tags}
					onTag={tag}
					onPreview={preview}
					onClose={onClose}
					onDraft={onDraft}
				/>
			}
		>
			<div
				className="flex flex-1 flex-col gap-6"
				{...quoteSource({ title: titleOf(saved), kind: "ref", id: saved.id })}
			>
				<Shown saved={saved} onPreview={preview} />
				<Note saved={saved} text={note} />
			</div>
			<FilePreview saved={saved} open={previewing} onOpenChange={setPreviewing} />
		</SidePeek>
	);
}

/**
 * The ref's note, written freely under it, as an idea is (headings, lists, bold, links), and
 * saved a moment after each pause and when the peek closes; clearing it takes it off. It fills
 * the rest of the peek, so a click under the ref starts writing. It is written live by everyone
 * with the ref open (live/text.ts).
 */
function Note({ saved, text: page }: { saved: Ref; text: LiveText }) {
	const write = useAutosave((note: string) => {
		page.saving(note);
		return api.setRefNote({ id: saved.id, note: noteOf(note) });
	}, saved.id);

	/** Shares what was typed with the room at once, and saves it once typing pauses. */
	function wrote(note: string) {
		page.wrote(note);
		write(note);
	}

	return (
		<div className="flex flex-1 flex-col border-hairline border-t pt-5">
			<MarkdownEditor
				value={textOf(saved.note)}
				shared={page.shared}
				onChange={wrote}
				label="Your note on this ref"
				placeholder="Why you saved it, what to take from it for your posts…"
				library={null}
			/>
		</div>
	);
}

/** The note to keep from what is written; none for nothing written. */
function noteOf(written: string): string | null {
	if (written.trim() === "") return null;
	return written;
}

/** What the editor starts with: the note, or nothing for none yet. */
function textOf(note: string | null): string {
	if (note === null) return "";
	return note;
}

/**
 * The peek's bar: the ref's tags and their menu, who else has it open, "Draft a post", a file's
 * Preview and Download, Open, and Remove.
 */
function Bar({
	saved,
	tags,
	onTag,
	onPreview,
	onClose,
	onDraft,
}: {
	/** The ref open. */
	saved: Ref;
	/** The org's content tags. */
	tags: ContentTag[];
	/** Tags it with all of `tagIds` from now on, its answer shared. */
	onTag: (tagIds: ContentTagId[]) => Promise<void>;
	/** Opens a file whole over the window. */
	onPreview: () => void;
	/** Closes the peek. */
	onClose: () => void;
	/** Drafts a post drawn from the ref. */
	onDraft: () => void;
}) {
	const item = useItem();

	/**
	 * Removes the ref, optimistically (hooks/optimistic/item.ts): the peek closes and the ref
	 * leaves the list at once, held out until it loads again; a refusal toasts, and the reload
	 * lists it again.
	 */
	function remove(id: RefId) {
		startTransition(async () => {
			onClose();
			await item.leave(api.removeRef(id));
		});
	}

	return (
		<>
			{saved.tags.map((tag) => (
				<TagLabel key={tag.id} tag={tag} />
			))}
			<TagMenu has={saved.tags} tags={tags} onTag={onTag} />
			<span className="ms-auto" />
			<Viewers item={{ kind: "ref", id: saved.id }} size="sm" />
			<Button variant="ghost" onClick={onDraft} className="flex items-center gap-1.5">
				<FilePen aria-hidden="true" className="size-4" />
				Draft a post
			</Button>
			<FileActions saved={saved} onPreview={onPreview} />
			<Open saved={saved} />
			<IconButton
				label="Remove this ref"
				hint={removing(saved)}
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={() => remove(saved.id)}
			/>
		</>
	);
}

/**
 * A file ref's Preview (over the window) and Download (to the Downloads folder); nothing for any
 * other kind, or a file gone from the library.
 */
function FileActions({ saved, onPreview }: { saved: Ref; onPreview: () => void }) {
	if (saved.kind !== "file" || saved.assetId === null) return null;
	return (
		<>
			<IconButton
				label="Preview"
				hint="Look at it whole, over the window"
				icon={<Maximize2 aria-hidden="true" className="size-4" />}
				onClick={onPreview}
			/>
			<DownloadButton assetId={saved.assetId} />
		</>
	);
}

/**
 * What removing a ref forgets: a link's kept page too; a file stays in the library.
 *
 * | kind  | hint                                                                     |
 * | ----- | ------------------------------------------------------------------------ |
 * | link  | Xsocial forgets it, the page it kept, its note and tags, for everyone…   |
 * | file  | Xsocial forgets it, its note and tags, for everyone… The file stays…     |
 */
export function removing(saved: Ref): string {
	const forgets = "its note and tags, for everyone in your org.";
	if (saved.kind === "link") return `Xsocial forgets it, the page it kept, ${forgets}`;
	if (saved.kind === "file")
		return `Xsocial forgets it, ${forgets} The file stays in your library.`;
	return `Xsocial forgets it, ${forgets}`;
}

/**
 * Opens a ref where it lives, in the browser: a post on LinkedIn, a link's page, a text's
 * source, the page a file goes with; nothing for one with no address.
 */
function Open({ saved }: { saved: Ref }) {
	const url = saved.url;
	if (url === null) return null;
	if (saved.kind === "linkedin-post")
		return <OpenButton label="Open on LinkedIn" open={() => api.openLinkedin(url)} />;
	return <OpenButton label="Open the page" open={() => api.openLink(url)} />;
}

/** An icon button opening an address in the browser; a failure toasts. */
function OpenButton({ label, open }: { label: string; open: () => Promise<unknown> }) {
	return (
		<IconButton
			label={label}
			icon={<ExternalLink aria-hidden="true" className="size-4" />}
			onClick={() => toastFailure(open())}
		/>
	);
}

/** All of a ref, by its kind; a file opening whole (`onPreview`) when clicked. */
function Shown({ saved, onPreview }: { saved: Ref; onPreview: () => void }) {
	if (saved.kind === "linkedin-post")
		return <PostCard post={saved} now={Date.now()} action={null} assetSrc={assetUrl} />;
	if (saved.kind === "link") return <Link saved={saved} />;
	if (saved.kind === "file") return <FileShown saved={saved} onPreview={onPreview} />;
	return <Text saved={saved} />;
}

/**
 * A link, as a preview of its page: its picture, site (and "page kept" once its text was saved
 * for Claude to read), title and description.
 *
 *   ┌──────────────────────────────┐
 *   │ (picture)                    │
 *   └──────────────────────────────┘
 *   ACME · PAGE KEPT
 *   Hiring at Acme
 *   How we hire, and why it takes a month.
 */
function Link({ saved }: { saved: Ref }) {
	return (
		<article className="flex flex-col gap-2">
			<Picture url={saved.imageUrl} alt={`The picture of ${titleOf(saved)}`} />
			<p className="font-mono text-eyebrow text-mute uppercase">{siteLine(saved)}</p>
			<h2 dir="auto" className="text-heading-md text-ink">
				{titleOf(saved)}
			</h2>
			<Described text={saved.text} />
		</article>
	);
}

/** A link's site, and "page kept" once its text was saved to read again: "Acme · page kept". */
export function siteLine(saved: Ref): string {
	const site = fromOf(saved);
	if (saved.pageLength === null) return site;
	return `${site} · page kept`;
}

/** A link's description, clamped to `DESCRIBED_LINES`; nothing when its page gives none. */
function Described({ text }: { text: string | null }) {
	if (text === null) return null;
	return <Clamped text={text} lines={DESCRIBED_LINES} className="text-body-md text-body" />;
}

/**
 * A link's picture, as its page names it, described as the page's ("The picture of Hiring at
 * Acme"); nothing when it names none or it can't be loaded (an old link's picture may be gone).
 */
function Picture({ url, alt }: { url: string | null; alt: string }) {
	const [broken, setBroken] = useState(false);
	if (url === null || broken) return null;
	return (
		<img
			src={url}
			alt={alt}
			onError={() => setBroken(true)}
			className="aspect-[1.91/1] w-full rounded-md border border-hairline object-cover"
		/>
	);
}

/** A text: its words as a quote, and where they come from, if said. */
function Text({ saved }: { saved: Ref }) {
	return (
		<figure className="flex flex-col gap-2">
			<blockquote
				dir="auto"
				className="whitespace-pre-line border-hairline border-s-2 ps-4 text-body-lg text-ink"
			>
				{saved.text}
			</blockquote>
			<Source url={saved.url} />
		</figure>
	);
}

/** "— acme.com": where a text comes from; nothing when not said. */
function Source({ url }: { url: string | null }) {
	if (url === null) return null;
	return <figcaption className="text-body-sm text-mute">— {hostOf(url)}</figcaption>;
}
