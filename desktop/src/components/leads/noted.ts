import type { Note } from "@/api";

// One change to a lead's notes, as it shows at once while the app answers (notes.tsx): a note
// added, its text edited, or removed.
export type NoteChange =
	| { kind: "added"; note: Note }
	| { kind: "edited"; id: string; text: string }
	| { kind: "removed"; id: string };

// The notes as `change` leaves them: one added goes last, as the app lists the newest last; one
// edited keeps its place with its new text; one removed is left out.
//
//   [a "Arabic"] + added b "Short"        → [a "Arabic", b "Short"]
//   [a "Arabic"] + edited a "Egyptian"    → [a "Egyptian"]
//   [a "Arabic", b "Short"] + removed a   → [b "Short"]
export function noted(notes: Note[], change: NoteChange): Note[] {
	if (change.kind === "added") return [...notes, change.note];
	if (change.kind === "removed") return notes.filter((note) => note.id !== change.id);
	return notes.map((note) => {
		if (note.id !== change.id) return note;
		return { ...note, text: change.text };
	});
}

// A note just added, shown under a stand-in id ("pending:<at>") until its own comes back with
// the reload.
export function pendingNote({ leadId, text, at }: { leadId: string; text: string; at: number }) {
	const note: Note = { id: `pending:${at}`, leadId, text, createdAt: at };
	return note;
}
