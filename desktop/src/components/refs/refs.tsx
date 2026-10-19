import { Button, IconButton, Notice, Page, PostCard, Skeleton } from "@xsocial/ui";
import { ExternalLink, Pencil, Trash2 } from "lucide-react";
import { type FormEvent, useState } from "react";

import { api, attempt, type Ref } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { type Loaded, useCommand } from "@/hooks/command";

// The posts the user saved as refs, references for writing their own, from the extension's
// panel beside LinkedIn (a company's posts), the latest saved first, each as the page showed it
// with the user's note on it. Claude reads the same (list_refs).
export function Refs() {
	const [refs] = useCommand(api.refs);
	return (
		<Page eyebrow="Saved from LinkedIn for your own posts" title="Refs">
			<RefList refs={refs} />
		</Page>
	);
}

function RefList({ refs }: { refs: Loaded<Ref[]> }) {
	if (refs.state === "loading") return <Loading />;
	if (refs.state === "failed") return <Unavailable what="your refs" />;
	if (refs.data.length === 0) return <Empty />;
	const now = Date.now();
	return (
		<ul className="flex flex-col gap-4">
			{refs.data.map((saved) => (
				<RefItem key={saved.id} saved={saved} now={now} />
			))}
		</ul>
	);
}

// One ref: the post, the buttons to open it on LinkedIn and to remove it, and the user's note.
function RefItem({ saved, now }: { saved: Ref; now: number }) {
	return (
		<li>
			<PostCard post={saved} now={now} action={<Actions saved={saved} />}>
				<RefNote saved={saved} />
			</PostCard>
		</li>
	);
}

function Actions({ saved }: { saved: Ref }) {
	return (
		<div className="flex shrink-0 gap-2">
			<IconButton
				label="Open on LinkedIn"
				icon={<ExternalLink aria-hidden="true" className="size-4" />}
				onClick={() => attempt(() => api.openLinkedin(saved.url))}
			/>
			<IconButton
				label="Remove this ref"
				hint="Xsocial forgets it and your note. Saving it again from LinkedIn brings the post back, without the note."
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={() => attempt(() => api.removeRef(saved.id))}
			/>
		</div>
	);
}

// The user's note on the ref, under a hairline: what they wrote, with a pencil to rewrite it, or
// a button to write one; while writing, a field with Save and Cancel.
function RefNote({ saved }: { saved: Ref }) {
	const [editing, setEditing] = useState(false);
	if (editing) return <EditNote saved={saved} onDone={() => setEditing(false)} />;
	if (saved.note === null) return <AddNote onAdd={() => setEditing(true)} />;
	return <Note note={saved.note} onEdit={() => setEditing(true)} />;
}

function Note({ note, onEdit }: { note: string; onEdit: () => void }) {
	return (
		<section className="flex items-start gap-2 border-hairline border-t pt-3">
			<div className="min-w-0 flex-1">
				<h3 className="font-mono text-eyebrow text-mute uppercase">Your note</h3>
				<p dir="auto" className="mt-1 whitespace-pre-line text-body-md text-ink">
					{note}
				</p>
			</div>
			<IconButton
				label="Edit your note"
				icon={<Pencil aria-hidden="true" className="size-4" />}
				onClick={onEdit}
			/>
		</section>
	);
}

function AddNote({ onAdd }: { onAdd: () => void }) {
	return (
		<div className="border-hairline border-t pt-3">
			<Button variant="ghost" onClick={onAdd} className="flex items-center gap-1.5">
				<Pencil aria-hidden="true" className="size-4" />
				Add a note
			</Button>
		</div>
	);
}

// What the field starts with: the note to rewrite, or nothing for a new one.
function draftOf(note: string | null): string {
	if (note === null) return "";
	return note;
}

// Writes the note; saving it blank takes it off.
function EditNote({ saved, onDone }: { saved: Ref; onDone: () => void }) {
	const [text, setText] = useState(draftOf(saved.note));

	async function save(event: FormEvent) {
		event.preventDefault();
		if (await attempt(() => api.setRefNote({ id: saved.id, note: text }))) onDone();
	}

	return (
		<form onSubmit={save} className="flex flex-col gap-2 border-hairline border-t pt-3">
			<textarea
				aria-label="Your note on this ref"
				dir="auto"
				rows={3}
				value={text}
				placeholder="Why you saved it, what to take from it for your posts…"
				onChange={(event) => setText(event.currentTarget.value)}
				className="min-h-20 rounded-sm border border-hairline bg-canvas-elevated px-3 py-2 text-body-md text-ink placeholder:text-faint"
			/>
			<div className="flex gap-2">
				<Button variant="primary" type="submit">
					Save
				</Button>
				<Button variant="ghost" onClick={onDone}>
					Cancel
				</Button>
			</div>
		</form>
	);
}

// No ref yet: where they come from.
function Empty() {
	return (
		<Notice tone="info" title="No refs yet">
			Open a company's posts on LinkedIn with the Xsocial extension's panel beside it, and save the
			posts you want to learn from. They show here, and Claude reads them when you write your own.
		</Notice>
	);
}

// Two refs' shape while they load: author, words, a photo.
function Loading() {
	return (
		<div className="flex flex-col gap-4">
			<span className="sr-only">Loading your refs</span>
			<RefSkeleton />
			<RefSkeleton />
		</div>
	);
}

function RefSkeleton() {
	return (
		<div className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-4">
			<div className="flex items-center gap-3">
				<Skeleton className="size-9 rounded-full" />
				<Skeleton className="h-4 w-40" />
				<Skeleton className="ms-auto size-8 rounded-full" />
				<Skeleton className="size-8 rounded-full" />
			</div>
			<Skeleton className="h-4 w-full" />
			<Skeleton className="h-4 w-2/3" />
			<Skeleton className="h-40 w-full" />
		</div>
	);
}
