import { Clamped, IconButton, MarkdownEditor, PostCard, SidePeek } from "@xsocial/ui";
import { ExternalLink, Trash2 } from "lucide-react";
import { useState } from "react";

import { api, attempt, type ContentTag, type Ref } from "@/api";
import { fromOf, hostOf, titleOf } from "@/components/content/refs/row";
import { TagLabel, TagMenu } from "@/components/content/tags";
import { useAutosave } from "@/hooks/autosave";
import { useFrame } from "@/hooks/frame";

// A ref opened in its side peek, as an idea opens: in its bar, its tags, Open and Remove; below,
// all of it, by its kind, and its note.
//
//   ┌──────────────────────────────────────────────────┐
//   │ (Hiring) 🏷                         [↗] [🗑] [×]  │
//   ├──────────────────────────────────────────────────┤
//   │ a post as LinkedIn showed it, a link's preview,  │
//   │ or a quote                                       │
//   │ ──────────────────────────────────────────────── │
//   │ Open with a question, like this.   ← the note,   │
//   │                                      written freely │
//   └──────────────────────────────────────────────────┘
//
// It shows the ref as the list last loaded it, so a change (a tag, a note) shows as the list
// reloads.
export function RefPeek({
	saved,
	tags,
	onClose,
}: {
	saved: Ref;
	tags: ContentTag[];
	onClose: () => void;
}) {
	const { panel } = useFrame();
	return (
		<SidePeek
			open
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
			title={titleOf(saved)}
			container={panel}
			actions={<Bar saved={saved} tags={tags} onClose={onClose} />}
		>
			<div className="flex flex-1 flex-col gap-6">
				<Shown saved={saved} />
				<Note saved={saved} />
			</div>
		</SidePeek>
	);
}

// The ref's note, written freely under it, as an idea is (headings, lists, bold, links), and
// saved a moment after each pause and when the peek closes; clearing it takes it off. It fills
// the rest of the peek, so a click under the ref starts writing.
function Note({ saved }: { saved: Ref }) {
	const write = useAutosave(
		(note) => api.setRefNote({ id: saved.id, note: noteOf(note) }),
		saved.id,
	);
	return (
		<div className="flex flex-1 flex-col border-hairline border-t pt-5">
			<MarkdownEditor
				value={textOf(saved.note)}
				onChange={write}
				label="Your note on this ref"
				placeholder="Why you saved it, what to take from it for your posts…"
				library={null}
			/>
		</div>
	);
}

// The note to keep from what is written; none for nothing written.
function noteOf(written: string): string | null {
	if (written.trim() === "") return null;
	return written;
}

// What the editor starts with: the note, or nothing for none yet.
function textOf(note: string | null): string {
	if (note === null) return "";
	return note;
}

function Bar({ saved, tags, onClose }: { saved: Ref; tags: ContentTag[]; onClose: () => void }) {
	return (
		<>
			{saved.tags.map((tag) => (
				<TagLabel key={tag.id} tag={tag} />
			))}
			<TagMenu
				has={saved.tags}
				tags={tags}
				onTag={(tagIds) => api.tagRef({ id: saved.id, tagIds })}
			/>
			<span className="ms-auto" />
			<Open saved={saved} />
			<IconButton
				label="Remove this ref"
				hint={removing(saved)}
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={async () => {
					if (await attempt(() => api.removeRef(saved.id))) onClose();
				}}
			/>
		</>
	);
}

// What removing a ref forgets: a link's kept page too.
function removing(saved: Ref): string {
	const kept = saved.kind === "link" ? ", the page it kept" : "";
	return `Xsocial forgets it${kept}, its note and tags, for everyone in your org.`;
}

// Opens a ref where it lives, in the browser: a post on LinkedIn, a link's page, a text's
// source; nothing for a text with none.
function Open({ saved }: { saved: Ref }) {
	const { url } = saved;
	if (url === null) return null;
	if (saved.kind === "linkedin-post") {
		return <OpenButton label="Open on LinkedIn" open={() => api.openLinkedin(url)} />;
	}
	return <OpenButton label="Open the page" open={() => api.openLink(url)} />;
}

function OpenButton({ label, open }: { label: string; open: () => Promise<unknown> }) {
	return (
		<IconButton
			label={label}
			icon={<ExternalLink aria-hidden="true" className="size-4" />}
			onClick={() => attempt(open)}
		/>
	);
}

// All of a ref, by its kind.
function Shown({ saved }: { saved: Ref }) {
	if (saved.kind === "linkedin-post") {
		return <PostCard post={saved} now={Date.now()} action={null} />;
	}
	if (saved.kind === "link") return <Link saved={saved} />;
	return <Text saved={saved} />;
}

// A link, as a preview of its page: its picture, site (and "page kept" once its text was saved
// for Claude to read), title and description.
//
//   ┌──────────────────────────────┐
//   │ (picture)                    │
//   └──────────────────────────────┘
//   ACME · PAGE KEPT
//   Hiring at Acme
//   How we hire, and why it takes a month.
function Link({ saved }: { saved: Ref }) {
	return (
		<article className="flex flex-col gap-2">
			<Picture url={saved.imageUrl} />
			<p className="font-mono text-eyebrow text-mute uppercase">{siteLine(saved)}</p>
			<h2 dir="auto" className="text-heading-md text-ink">
				{titleOf(saved)}
			</h2>
			<Described text={saved.text} />
		</article>
	);
}

// A link's site, and "page kept" once its text was saved to read again: "Acme · page kept".
export function siteLine(saved: Ref): string {
	const site = fromOf(saved);
	if (saved.pageLength === null) return site;
	return `${site} · page kept`;
}

function Described({ text }: { text: string | null }) {
	if (text === null) return null;
	return <Clamped text={text} lines={6} className="text-body-md text-body" />;
}

// A link's picture, as its page names it; nothing when it names none or it can't be loaded (an
// old link's picture may be gone).
function Picture({ url }: { url: string | null }) {
	const [broken, setBroken] = useState(false);
	if (url === null || broken) return null;
	return (
		<img
			src={url}
			alt=""
			onError={() => setBroken(true)}
			className="aspect-[1.91/1] w-full rounded-md border border-hairline object-cover"
		/>
	);
}

// A text: its words as a quote, and where they come from, if said.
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

// "— acme.com": where a text comes from; nothing when not said.
function Source({ url }: { url: string | null }) {
	if (url === null) return null;
	return <figcaption className="text-body-sm text-mute">— {hostOf(url)}</figcaption>;
}
