import type { LeadId } from "@xsocial/common";
import { AgentIcon, GrowingText, IconButton, Skeleton, useAgent } from "@xsocial/ui";
import { Pencil, Plus, Trash2 } from "lucide-react";
import { startTransition, useOptimistic, useState } from "react";

import { api, type Lead, type Note, toastFailure } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { type NoteChange, noted, pendingNote } from "@/components/leads/noted";
import { leadLabel } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

/**
 * Shows `change` on the notes at once, asks the app for it with `act`, then holds it until the
 * notes load again; a refusal toasts, and the reload puts back what was. Called inside a
 * `startTransition`.
 */
type Noting = (change: NoteChange, act: () => Promise<unknown>) => Promise<void>;

/**
 * What the user taught Claude about engaging with a lead: every proposal for them is written to
 * follow all of it. Compact, for a narrow place (a lead's properties panel, under their row on
 * Leads), with no frame of its own, Linear-style: a header with ✦ to talk the notes over with
 * the Xsocial agent, which can rewrite them itself; the notes as lines, edited or deleted from
 * the buttons their hover shows; and a quiet line adding one. Editing and adding are inline:
 * Enter saves, Escape lets go.
 *
 * Every change is optimistic (noted.ts): a note added, edited or deleted shows so at once, held
 * until the notes load again, which undoes what the app refused.
 *
 *   Notes                                           ✦
 *   Reply in Egyptian Arabic                     ✎ 🗑   ← on hover
 *   + Add a note…
 */
export function LeadNotes({ lead }: { lead: Lead }) {
	const [loaded, reload] = useCommand(() => api.leadNotes(lead.id), lead.id, {
		topics: ["leads"],
	});
	const [notes, showChange] = useOptimistic<Loaded<Note[]>, NoteChange>(loaded, changed);
	const ask = useAgent();
	const name = leadLabel(lead);

	/** Each change: shown at once, asked of the app, held until the notes load again. */
	const changeNotes: Noting = async (change, act) => {
		showChange(change);
		await toastFailure(act());
		await reload();
	};

	/** Opens a chat with the agent about the lead's notes, its first message written. */
	function improve() {
		ask({ draft: `Help me improve my notes about ${name}.`, proposalId: null });
	}

	return (
		<div className="flex flex-col gap-2">
			<div className="flex items-center gap-2">
				<h3 className="text-label-sm text-ink">Notes</h3>
				<span className="ms-auto">
					<IconButton
						label="Improve with Xsocial"
						hint={`Talk your notes about ${name} over with the Xsocial agent, which can rewrite them.`}
						size="sm"
						icon={<AgentIcon className="size-4" />}
						onClick={improve}
					/>
				</span>
			</div>
			<NoteList notes={notes} onNote={changeNotes} />
			<AddNote leadId={lead.id} onNote={changeNotes} />
		</div>
	);
}

/** The notes loaded with `change` shown on them; still loading or failed, as they are. */
function changed(notes: Loaded<Note[]>, change: NoteChange): Loaded<Note[]> {
	if (notes.state !== "ready") return notes;
	return { state: "ready", data: noted(notes.data, change) };
}

/** The notes once they load, their shape while they do, or a hint of what to write while none. */
function NoteList({ notes, onNote }: { notes: Loaded<Note[]>; onNote: Noting }) {
	if (notes.state === "loading") return <Skeleton className="h-5 w-full" label="Loading notes" />;
	if (notes.state === "failed") return <Unavailable what="the notes" />;
	if (notes.data.length === 0) return <NoNotes />;
	return (
		<ul className="flex flex-col">
			{notes.data.map((note) => (
				<NoteItem key={note.id} note={note} onNote={onNote} />
			))}
		</ul>
	);
}

/** In the place of the notes while there are none: what to write, with an example. */
function NoNotes() {
	return (
		<p className="text-body-sm text-mute">
			How Xsocial should engage with them, e.g. "Reply in Egyptian Arabic".
		</p>
	);
}

/** A note as a line, with edit and delete on hover, or, while editing, the line as a field. */
function NoteItem({ note, onNote }: { note: Note; onNote: Noting }) {
	const [editing, setEditing] = useState(false);
	if (editing) return <EditNote note={note} onNote={onNote} onDone={() => setEditing(false)} />;

	/** Takes the note off the list at once, and deletes it. */
	function remove() {
		startTransition(() => onNote({ kind: "removed", id: note.id }, () => api.removeNote(note.id)));
	}

	return (
		<li className="group flex min-h-7 items-start gap-1 py-0.5">
			<p dir="auto" className="min-w-0 flex-1 py-0.5 text-body-sm text-ink">
				{note.text}
			</p>
			<span className="flex shrink-0 opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
				<IconButton
					label="Edit this note"
					size="sm"
					icon={<Pencil aria-hidden="true" className="size-4" />}
					onClick={() => setEditing(true)}
				/>
				<IconButton
					label="Delete this note"
					size="sm"
					icon={<Trash2 aria-hidden="true" className="size-4" />}
					onClick={remove}
				/>
			</span>
		</li>
	);
}

/**
 * The note as a field, taking the caret: Enter saves it, back to a line with the new text at
 * once; Escape leaves it as it was.
 */
function EditNote({ note, onNote, onDone }: { note: Note; onNote: Noting; onDone: () => void }) {
	const [text, setText] = useState(note.text);

	/** Back to a line with the new text at once, and saves it; a field of only spaces stays. */
	function save() {
		if (text.trim() === "") return;
		onDone();
		startTransition(() =>
			onNote({ kind: "edited", id: note.id, text }, () => api.updateNote({ id: note.id, text })),
		);
	}

	return (
		<li className="py-0.5">
			<div className="rounded-sm border border-mute px-2 py-1">
				<GrowingText
					value={text}
					onChange={setText}
					label="Edit the note"
					singleLine
					focusOnMount
					onSubmit={save}
					onCancel={onDone}
					className="text-body-sm text-ink"
				/>
			</div>
		</li>
	);
}

/**
 * "+ Add a note…", quiet: Enter adds what was written, listed at once, and clears the line for
 * the next; Escape clears it.
 */
function AddNote({ leadId, onNote }: { leadId: LeadId; onNote: Noting }) {
	const [text, setText] = useState("");

	/** Lists the note written at once, clears the line, and adds it; only spaces, nothing. */
	function add() {
		if (text.trim() === "") return;
		const note = pendingNote({ leadId, text, at: Date.now() });
		setText("");
		startTransition(() =>
			onNote({ kind: "added", note }, () => api.addNote({ leadId, text: note.text })),
		);
	}

	return (
		<div className="flex items-center gap-2 text-mute">
			<Plus aria-hidden="true" className="size-3.5 shrink-0" />
			<GrowingText
				value={text}
				onChange={setText}
				label="A new note"
				placeholder="Add a note…"
				singleLine
				onSubmit={add}
				onCancel={() => setText("")}
				className="text-body-sm text-ink"
			/>
		</div>
	);
}
