import { type FormEvent, useState } from "react";

import { type Added, api, attempt, type Lead } from "@/api";
import { Avatar } from "@/components/common/avatar";
import { Button } from "@/components/common/button";
import { Page } from "@/components/common/page";
import { Skeleton } from "@/components/common/skeleton";
import { Unavailable } from "@/components/common/unavailable";
import { LeadNotes } from "@/components/leads/notes";
import { date, leadLabel, plural } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

// The Leads screen: paste LinkedIn profiles to monitor, see who is monitored, remove someone.
export function Leads() {
	const [leads, reload] = useCommand(api.leads);

	return (
		<Page eyebrow="Monitored at 8am and 1pm" title="Leads">
			<AddForm onAdded={reload} />
			<LeadList leads={leads} onRemoved={reload} />
		</Page>
	);
}

// Takes a profile link, added with Enter or the button. Several pasted at once, separated by
// spaces or commas, are all added: the native side splits them.
function AddForm({ onAdded }: { onAdded: () => void }) {
	const [text, setText] = useState("");
	const [result, setResult] = useState<Added | null>(null);

	async function submit(event: FormEvent) {
		event.preventDefault();
		await attempt(async () => {
			setResult(await api.addLeads(text));
			setText("");
			onAdded();
		});
	}

	return (
		<form
			onSubmit={submit}
			className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-5"
		>
			<label htmlFor="profile" className="text-label-sm text-ink">
				LinkedIn profile
			</label>
			<div className="flex gap-3">
				<input
					id="profile"
					type="text"
					inputMode="url"
					autoComplete="off"
					value={text}
					onChange={(event) => setText(event.currentTarget.value)}
					placeholder="https://www.linkedin.com/in/jane-doe"
					className="h-8 flex-1 rounded-sm border border-hairline bg-canvas-elevated px-3 font-mono text-body-md text-ink placeholder:text-faint"
				/>
				<Button variant="primary" type="submit" disabled={text.trim() === ""}>
					Add
				</Button>
			</div>
			<AddResult result={result} />
		</form>
	);
}

// "Added 3 leads." and, when some lines were not profiles, which ones: about what was just typed,
// so shown by the form rather than as a toast.
function AddResult({ result }: { result: Added | null }) {
	if (result === null) return null;
	return (
		<span className="text-body-sm text-body">
			Added {plural(result.leads.length, "lead", "leads")}.
			<Rejected rejected={result.rejected} />
		</span>
	);
}

function Rejected({ rejected }: { rejected: string[] }) {
	if (rejected.length === 0) return null;
	return <span className="text-error"> Not a LinkedIn profile: {rejected.join(", ")}</span>;
}

function LeadList({ leads, onRemoved }: { leads: Loaded<Lead[]>; onRemoved: () => void }) {
	if (leads.state === "loading") return <ListSkeleton />;
	if (leads.state === "failed") return <Unavailable what="the leads" />;
	if (leads.data.length === 0) {
		return <p className="py-8 text-center text-body-md text-mute">No leads yet.</p>;
	}
	return (
		<ul className="divide-y divide-hairline rounded-md border border-hairline bg-canvas-elevated">
			{leads.data.map((lead) => (
				<LeadRow key={lead.id} lead={lead} onRemoved={onRemoved} />
			))}
		</ul>
	);
}

// A lead with a link to their profile. Removing keeps their history, so adding them back later
// does not show old activity as new.
//
// Its Notes button opens what the user taught Claude about engaging with them (notes.tsx).
function LeadRow({ lead, onRemoved }: { lead: Lead; onRemoved: () => void }) {
	const [notes, setNotes] = useState(false);

	async function remove() {
		await attempt(() => api.removeLead(lead.id));
		onRemoved();
	}

	return (
		<li className="px-5 py-3">
			<div className="flex items-center gap-3">
				<Avatar label={leadLabel(lead)} url={lead.pictureUrl} size="md" />
				<div className="min-w-0">
					<button
						type="button"
						className="cursor-pointer text-label-sm text-ink hover:text-link hover:underline"
						onClick={() => attempt(() => api.openLinkedin(lead.linkedinUrl))}
					>
						<bdi>{leadLabel(lead)}</bdi>
					</button>
					<p className="truncate font-mono text-body-sm text-mute">{lead.linkedinUrl}</p>
				</div>
				<span className="ms-auto shrink-0 text-body-sm text-mute">
					Added {date(lead.createdAt)}
				</span>
				<Button variant="ghost" aria-expanded={notes} onClick={() => setNotes(!notes)}>
					Notes
				</Button>
				<Button variant="ghost" onClick={remove}>
					Remove
				</Button>
			</div>
			<Notes open={notes} lead={lead} />
		</li>
	);
}

function Notes({ open, lead }: { open: boolean; lead: Lead }) {
	if (!open) return null;
	return <LeadNotes lead={lead} />;
}

function ListSkeleton() {
	return (
		<div className="flex flex-col gap-2">
			<Skeleton className="h-14 w-full" label="Loading leads" />
			<Skeleton className="h-14 w-full" />
		</div>
	);
}
