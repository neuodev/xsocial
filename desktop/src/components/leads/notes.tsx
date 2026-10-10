import { Pencil, Sparkles, Trash2 } from "lucide-react";
import { type FormEvent, useState } from "react";

import { api, attempt, type Lead, type Note } from "@/api";
import { Button, IconButton } from "@/components/common/button";
import { Skeleton } from "@/components/common/skeleton";
import { Unavailable } from "@/components/common/unavailable";
import { leadLabel } from "@/format";
import { useAgent } from "@/hooks/agent";
import { type Loaded, useCommand } from "@/hooks/command";

// What the user taught Claude about engaging with a lead, under their row: every proposal for
// them is written to follow all of it. Each note can be edited or deleted by hand, a new one
// added, or the whole set talked over with the Xsocial agent, which can rewrite them itself.
export function LeadNotes({ lead }: { lead: Lead }) {
	const [notes] = useCommand(() => api.leadNotes(lead.id), lead.id);
	const ask = useAgent();
	const name = leadLabel(lead);

	return (
		<div className="mt-3 ms-12 flex flex-col gap-3 rounded-sm bg-hairline-soft p-3">
			<div className="flex items-center gap-2">
				<p className="text-label-sm text-ink">
					What Xsocial follows for <bdi>{name}</bdi>
				</p>
				<Button
					variant="ghost"
					className="ms-auto flex items-center gap-1.5"
					onClick={() =>
						ask({ draft: `Help me improve my notes about ${name}.`, proposalId: null })
					}
				>
					<Sparkles aria-hidden="true" className="size-4" />
					Improve with Xsocial
				</Button>
			</div>
			<NoteList notes={notes} />
			<AddNote leadId={lead.id} />
		</div>
	);
}

function NoteList({ notes }: { notes: Loaded<Note[]> }) {
	if (notes.state === "loading") return <Skeleton className="h-8 w-full" label="Loading notes" />;
	if (notes.state === "failed") return <Unavailable what="the notes" />;
	if (notes.data.length === 0) {
		return (
			<p className="text-body-sm text-mute">
				No notes yet. Add how you want to engage with them, e.g. "Reply in Egyptian Arabic".
			</p>
		);
	}
	return (
		<ul className="flex flex-col gap-1">
			{notes.data.map((note) => (
				<NoteItem key={note.id} note={note} />
			))}
		</ul>
	);
}

// A note as text with edit and delete buttons, or, while editing, a field to rewrite it.
function NoteItem({ note }: { note: Note }) {
	const [editing, setEditing] = useState(false);
	if (editing) return <EditNote note={note} onDone={() => setEditing(false)} />;
	return (
		<li className="flex items-center gap-2">
			<p dir="auto" className="min-w-0 flex-1 text-body-md text-ink">
				{note.text}
			</p>
			<IconButton
				label="Edit this note"
				icon={<Pencil aria-hidden="true" className="size-4" />}
				onClick={() => setEditing(true)}
			/>
			<IconButton
				label="Delete this note"
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={() => attempt(() => api.removeNote(note.id))}
			/>
		</li>
	);
}

function EditNote({ note, onDone }: { note: Note; onDone: () => void }) {
	const [text, setText] = useState(note.text);

	async function save(event: FormEvent) {
		event.preventDefault();
		if (await attempt(() => api.updateNote({ id: note.id, text }))) onDone();
	}

	return (
		<li>
			<form onSubmit={save} className="flex items-center gap-2">
				<NoteField label="Edit the note" value={text} onChange={setText} />
				<Button variant="primary" type="submit" disabled={text.trim() === ""}>
					Save
				</Button>
				<Button variant="ghost" onClick={onDone}>
					Cancel
				</Button>
			</form>
		</li>
	);
}

function AddNote({ leadId }: { leadId: string }) {
	const [text, setText] = useState("");

	async function add(event: FormEvent) {
		event.preventDefault();
		if (await attempt(() => api.addNote({ leadId, text }))) setText("");
	}

	return (
		<form onSubmit={add} className="flex items-center gap-2">
			<NoteField label="A new note" value={text} onChange={setText} placeholder="Add a note…" />
			<Button variant="ghost" type="submit" disabled={text.trim() === ""}>
				Add
			</Button>
		</form>
	);
}

function NoteField({
	label,
	value,
	onChange,
	placeholder,
}: {
	label: string;
	value: string;
	onChange: (value: string) => void;
	placeholder?: string;
}) {
	return (
		<input
			aria-label={label}
			dir="auto"
			type="text"
			value={value}
			placeholder={placeholder}
			onChange={(event) => onChange(event.currentTarget.value)}
			className="h-8 min-w-0 flex-1 rounded-sm border border-hairline bg-canvas-elevated px-3 text-body-md text-ink placeholder:text-faint"
		/>
	);
}
