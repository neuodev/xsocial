import { type FormEvent, useState } from "react";

import { type Added, api, attempt, type Lead } from "@/api";
import { Button } from "@/components/common/button";
import { Notice } from "@/components/common/notice";
import { Page } from "@/components/common/page";
import { Skeleton } from "@/components/common/skeleton";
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

// Takes one or many profile links, one per line or separated by commas or spaces, as copied
// from a spreadsheet column.
function AddForm({ onAdded }: { onAdded: () => void }) {
	const [text, setText] = useState("");
	const [result, setResult] = useState<Added | null>(null);
	const [error, setError] = useState<string | null>(null);

	async function submit(event: FormEvent) {
		event.preventDefault();
		const failed = await attempt(async () => {
			setResult(await api.addLeads(text));
			setText("");
			onAdded();
		});
		setError(failed);
	}

	return (
		<form
			onSubmit={submit}
			className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-5"
		>
			<label htmlFor="profiles" className="text-label-sm text-ink">
				LinkedIn profiles
			</label>
			<textarea
				id="profiles"
				rows={3}
				value={text}
				onChange={(event) => setText(event.currentTarget.value)}
				placeholder="https://www.linkedin.com/in/jane-doe"
				className="rounded-sm border border-hairline bg-canvas-elevated px-3 py-2 font-mono text-body-md text-ink placeholder:text-faint"
			/>
			<div className="flex items-center gap-3">
				<Button variant="primary" type="submit" disabled={text.trim() === ""}>
					Add
				</Button>
				<AddResult result={result} error={error} />
			</div>
		</form>
	);
}

// "Added 3 leads." and, when some lines were not profiles, which ones.
function AddResult({ result, error }: { result: Added | null; error: string | null }) {
	if (error !== null) return <span className="text-body-sm text-error">{error}</span>;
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
	if (leads.state === "failed") {
		return (
			<Notice tone="warning" title="Could not load the leads">
				{leads.error}
			</Notice>
		);
	}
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
function LeadRow({ lead, onRemoved }: { lead: Lead; onRemoved: () => void }) {
	async function remove() {
		await attempt(() => api.removeLead(lead.id));
		onRemoved();
	}

	return (
		<li className="flex items-center gap-3 px-5 py-3">
			<div className="min-w-0">
				<button
					type="button"
					className="text-label-sm text-ink hover:text-link"
					onClick={() => api.openLinkedin(lead.linkedinUrl)}
				>
					{leadLabel(lead)}
				</button>
				<p className="truncate font-mono text-body-sm text-mute">{lead.linkedinUrl}</p>
			</div>
			<span className="ms-auto shrink-0 text-body-sm text-mute">Added {date(lead.createdAt)}</span>
			<Button variant="ghost" onClick={remove}>
				Remove
			</Button>
		</li>
	);
}

function ListSkeleton() {
	return (
		<div className="flex flex-col gap-2">
			<Skeleton className="h-14 w-full" label="Loading leads" />
			<Skeleton className="h-14 w-full" />
		</div>
	);
}
