import { Pencil } from "lucide-react";
import { type FormEvent, useState } from "react";

import { Button, IconButton } from "@/button";

// The user's note on a ref, at the foot of its card (PostCard's children), on the window's Refs
// screen and in the extension's panel once a post is saved: what they wrote, with a pencil to
// rewrite it, or a button to write one; while writing, a field with Save and Cancel.
//
// `save` writes the note through the app as each one reaches it (the window's command, the
// panel's MCP tool) and says whether it worked, having told the user why not; the field stays
// open on a failure. A blank note takes it off.
export function RefNote({
	note,
	save,
}: {
	note: string | null;
	save: (note: string) => Promise<boolean>;
}) {
	const [editing, setEditing] = useState(false);
	if (editing) return <EditNote note={note} save={save} onDone={() => setEditing(false)} />;
	if (note === null) return <AddNote onAdd={() => setEditing(true)} />;
	return <Note note={note} onEdit={() => setEditing(true)} />;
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

function EditNote({
	note,
	save,
	onDone,
}: {
	note: string | null;
	save: (note: string) => Promise<boolean>;
	onDone: () => void;
}) {
	const [text, setText] = useState(draftOf(note));
	const [saving, setSaving] = useState(false);

	async function submit(event: FormEvent) {
		event.preventDefault();
		setSaving(true);
		const saved = await save(text);
		setSaving(false);
		if (saved) onDone();
	}

	return (
		<form onSubmit={submit} className="flex flex-col gap-2 border-hairline border-t pt-3">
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
				<Button variant="primary" type="submit" disabled={saving}>
					<SaveLabel saving={saving} />
				</Button>
				<Button variant="ghost" onClick={onDone}>
					Cancel
				</Button>
			</div>
		</form>
	);
}

function SaveLabel({ saving }: { saving: boolean }) {
	if (saving) return "Saving…";
	return "Save";
}
