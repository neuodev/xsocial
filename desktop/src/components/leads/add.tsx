import { Button, Dialog, GrowingText, Switch } from "@xsocial/ui";
import { Plus } from "lucide-react";
import { useState } from "react";

import { type Added, api, toastFailure } from "@/api";
import { plural } from "@/format";
import { toastDone } from "@/toasts";

// Linear's New issue, for leads (@xsocial/ui's `Dialog`): the LinkedIn profiles to monitor,
// pasted into a large borderless field, one or several, separated by spaces, commas or lines (the
// native side splits them); then, at its foot, "Add more" and "Add leads", the dialog's one
// primary action, which ⌘↵ presses too.
//
//   ╭──────────────────────────────────────────────────────────────╮
//   │ (Leads) › Add leads                                      [×] │
//   │                                                              │
//   │ Paste LinkedIn profiles…                                     │
//   │ One or several, separated by spaces, commas or new lines.    │
//   │                                                              │
//   │                            (○ Add more)  (+ Add leads)       │
//   ╰──────────────────────────────────────────────────────────────╯
//
// Added, it closes, saying so in a toast ("Added 3 leads."), unless "Add more" is on, or some
// lines were not profiles or are on the blocklist: then it stays, emptied, saying what came of
// them under the field. Mounted only while open, so each opening starts afresh.
export function AddLeads({ open, onClose }: { open: boolean; onClose: () => void }) {
	if (!open) return null;
	return (
		<Dialog
			open
			onOpenChange={(next) => {
				if (!next) onClose();
			}}
			context="Leads"
			title="Add leads"
			size="medium"
		>
			<Form onClose={onClose} />
		</Dialog>
	);
}

function Form({ onClose }: { onClose: () => void }) {
	const [text, setText] = useState("");
	const [more, setMore] = useState(false);
	const [result, setResult] = useState<Added | null>(null);
	const [busy, setBusy] = useState(false);
	// Pressed with nothing pasted: the field says what it needs, rather than the button being
	// disabled with no word why.
	const [missing, setMissing] = useState(false);

	// Adds what was pasted; then closes, or, with "Add more" on or something refused, stays,
	// emptied, saying what came of it. With nothing pasted, says so under the field instead.
	async function add() {
		if (busy) return;
		if (text.trim() === "") return setMissing(true);
		setBusy(true);

		/** Adds the leads pasted; then says what came of them, or closes. */
		async function addLeads() {
			const added = await api.addLeads(text);
			setText("");
			if (more || refused(added)) return setResult(added);
			toastDone(addedText(added));
			onClose();
		}

		await toastFailure(addLeads());
		setBusy(false);
	}

	return (
		<div className="flex flex-col gap-4">
			<div className="flex min-h-32 flex-col gap-2">
				<GrowingText
					value={text}
					onChange={(next) => {
						setText(next);
						setResult(null);
						setMissing(false);
					}}
					label="LinkedIn profiles"
					placeholder="Paste LinkedIn profiles…"
					focusOnMount
					onSubmit={add}
					className="text-heading-md text-ink"
				/>
				<Hint missing={missing} />
				<Result result={result} />
			</div>
			<div className="flex items-center justify-end gap-3">
				<Switch checked={more} onChange={setMore} label="Add more" text="Add more" size="sm" />
				<Button variant="primary" icon={<Plus aria-hidden="true" />} busy={busy} onClick={add}>
					Add leads
				</Button>
			</div>
		</div>
	);
}

// The line under the field: what to paste, in grey; or, once Add leads was pressed with nothing
// pasted, that one is needed, in red, until something is typed.
function Hint({ missing }: { missing: boolean }) {
	if (missing) {
		return (
			<p role="alert" className="text-body-sm text-error">
				Paste at least one LinkedIn profile to add.
			</p>
		);
	}
	return (
		<p className="text-body-sm text-mute">
			One or several, separated by spaces, commas or new lines.
		</p>
	);
}

// Whether some of what was pasted was refused: not a profile, or on the blocklist.
function refused(added: Added): boolean {
	return added.rejected.length > 0 || added.blocked.length > 0;
}

// "Added 1 lead.", "Added 3 leads."
function addedText(added: Added): string {
	return `Added ${plural(added.leads.length, "lead", "leads")}.`;
}

// "Added 3 leads." and, when some lines were not profiles or are on the blocklist, which ones.
function Result({ result }: { result: Added | null }) {
	if (result === null) return null;
	return (
		<p className="text-body-sm text-body">
			{addedText(result)}
			<Rejected rejected={result.rejected} />
			<Blocked blocked={result.blocked} />
		</p>
	);
}

// Profiles on the blocklist (kept in the Chrome extension's settings), which are never added.
function Blocked({ blocked }: { blocked: string[] }) {
	if (blocked.length === 0) return null;
	return <span className="text-error"> On your blocklist, not added: {blocked.join(", ")}</span>;
}

function Rejected({ rejected }: { rejected: string[] }) {
	if (rejected.length === 0) return null;
	return <span className="text-error"> Not a LinkedIn profile: {rejected.join(", ")}</span>;
}
