import { Avatar, Button, IconButton, Page, Skeleton } from "@xsocial/ui";
import { NotebookPen, Search, Trash2 } from "lucide-react";
import { type FormEvent, useState } from "react";

import { type Added, api, attempt, type Lead } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { allToggled, matches, pickedAmong, toggled } from "@/components/leads/filter";
import { LeadNotes } from "@/components/leads/notes";
import { date, leadLabel, plural } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

// The Leads screen: paste LinkedIn profiles to monitor, find someone among the monitored, pick
// one or several to remove at once.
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

// "Added 3 leads." and, when some lines were not profiles or are on the blocklist, which ones:
// about what was just typed, so shown by the form rather than as a toast.
function AddResult({ result }: { result: Added | null }) {
	if (result === null) return null;
	return (
		<span className="text-body-sm text-body">
			Added {plural(result.leads.length, "lead", "leads")}.
			<Rejected rejected={result.rejected} />
			<Blocked blocked={result.blocked} />
		</span>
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

function LeadList({ leads, onRemoved }: { leads: Loaded<Lead[]>; onRemoved: () => void }) {
	if (leads.state === "loading") return <ListSkeleton />;
	if (leads.state === "failed") return <Unavailable what="the leads" />;
	if (leads.data.length === 0) {
		return <p className="py-8 text-center text-body-md text-mute">No leads yet.</p>;
	}
	return <Monitored leads={leads.data} onRemoved={onRemoved} />;
}

// The leads, with a search over them and a selection to remove several at once. The selection
// holds ids; the toolbar counts and removes only the picked leads the search shows (filter.ts),
// so a lead picked and then hidden by a search is never removed out of sight.
function Monitored({ leads, onRemoved }: { leads: Lead[]; onRemoved: () => void }) {
	const [query, setQuery] = useState("");
	const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
	const shown = leads.filter((lead) => matches(lead, query));
	const picked = pickedAmong(shown, selected);

	async function remove(ids: string[]) {
		await attempt(() => api.removeLeads(ids));
		setSelected((now) => new Set([...now].filter((id) => !ids.includes(id))));
		onRemoved();
	}

	return (
		<div className="flex flex-col gap-3">
			<SearchBox query={query} onChange={setQuery} />
			<div className="rounded-md border border-hairline bg-canvas-elevated">
				<Toolbar
					shown={shown}
					picked={picked}
					onToggleAll={() => setSelected(allToggled(shown, selected))}
					onRemove={() => remove(picked.map((lead) => lead.id))}
				/>
				<Rows
					shown={shown}
					query={query}
					selected={selected}
					onToggle={(id) => setSelected(toggled(selected, id))}
					onRemove={(id) => remove([id])}
				/>
			</div>
		</div>
	);
}

// Finds leads by name or profile address as you type.
function SearchBox({ query, onChange }: { query: string; onChange: (query: string) => void }) {
	return (
		<div className="relative">
			<Search
				aria-hidden="true"
				className="pointer-events-none absolute start-3 top-1/2 size-4 -translate-y-1/2 text-mute"
			/>
			<input
				type="search"
				aria-label="Search leads"
				autoComplete="off"
				value={query}
				onChange={(event) => onChange(event.currentTarget.value)}
				placeholder="Search by name or profile"
				className="h-8 w-full rounded-sm border border-hairline bg-canvas-elevated ps-9 pe-3 text-body-md text-ink placeholder:text-faint"
			/>
		</div>
	);
}

type ToolbarProps = {
	shown: Lead[];
	picked: Lead[];
	onToggleAll: () => void;
	onRemove: () => void;
};

// Above the rows: a box picking every lead shown (or none), how many are shown or picked, and,
// once some are picked, the button that removes them together.
function Toolbar({ shown, picked, onToggleAll, onRemove }: ToolbarProps) {
	const all = shown.length > 0 && picked.length === shown.length;
	return (
		<div className="flex h-12 items-center gap-3 border-b border-hairline px-5">
			<input
				type="checkbox"
				aria-label="Select all leads shown"
				checked={all}
				disabled={shown.length === 0}
				onChange={onToggleAll}
				className="size-4 accent-primary"
			/>
			<Count shown={shown.length} picked={picked.length} />
			<RemovePicked count={picked.length} onRemove={onRemove} />
		</div>
	);
}

// "13 leads", or "3 selected" once some are picked.
function Count({ shown, picked }: { shown: number; picked: number }) {
	if (picked === 0) {
		return <span className="text-body-sm text-mute">{plural(shown, "lead", "leads")}</span>;
	}
	return <span className="text-label-sm text-ink">{picked} selected</span>;
}

function RemovePicked({ count, onRemove }: { count: number; onRemove: () => void }) {
	if (count === 0) return null;
	return (
		<Button variant="ghost" onClick={onRemove} className="ms-auto flex items-center gap-1.5">
			<Trash2 aria-hidden="true" className="size-4" />
			Remove {count}
		</Button>
	);
}

type RowsProps = {
	shown: Lead[];
	query: string;
	selected: ReadonlySet<string>;
	onToggle: (id: string) => void;
	onRemove: (id: string) => void;
};

function Rows({ shown, query, selected, onToggle, onRemove }: RowsProps) {
	if (shown.length === 0) return <NoMatch query={query} />;
	return (
		<ul className="divide-y divide-hairline">
			{shown.map((lead) => (
				<LeadRow
					key={lead.id}
					lead={lead}
					picked={selected.has(lead.id)}
					onToggle={() => onToggle(lead.id)}
					onRemove={() => onRemove(lead.id)}
				/>
			))}
		</ul>
	);
}

function NoMatch({ query }: { query: string }) {
	return (
		<p className="px-5 py-8 text-center text-body-md text-mute">
			No leads match “<bdi>{query.trim()}</bdi>”.
		</p>
	);
}

type LeadRowProps = {
	lead: Lead;
	picked: boolean;
	onToggle: () => void;
	onRemove: () => void;
};

// A lead with a box to pick them, a link to their profile, and two icon buttons: their notes
// (what the user taught Claude about engaging with them, notes.tsx) and removing them alone.
// Removing keeps their history, so adding them back later does not show old activity as new.
function LeadRow({ lead, picked, onToggle, onRemove }: LeadRowProps) {
	const [notes, setNotes] = useState(false);
	const name = leadLabel(lead);

	return (
		<li className="px-5 py-3">
			<div className="flex items-center gap-3">
				<input
					type="checkbox"
					aria-label={`Select ${name}`}
					checked={picked}
					onChange={onToggle}
					className="size-4 shrink-0 accent-primary"
				/>
				<Avatar label={name} url={lead.pictureUrl} size="md" />
				<div className="min-w-0">
					<button
						type="button"
						className="cursor-pointer text-label-sm text-ink hover:text-link hover:underline"
						onClick={() => attempt(() => api.openLinkedin(lead.linkedinUrl))}
					>
						<bdi>{name}</bdi>
					</button>
					<About lead={lead} />
				</div>
				<span className="ms-auto shrink-0 text-body-sm text-mute">
					Added {date(lead.createdAt)}
				</span>
				<IconButton
					label={`Notes about ${name}`}
					icon={<NotebookPen aria-hidden="true" className="size-4" />}
					aria-expanded={notes}
					onClick={() => setNotes(!notes)}
				/>
				<IconButton
					label={`Remove ${name}`}
					icon={<Trash2 aria-hidden="true" className="size-4" />}
					onClick={onRemove}
				/>
			</div>
			<Notes open={notes} lead={lead} />
		</li>
	);
}

// The line under a lead's name: what they do and where, as the page they were added from showed
// it, else their profile's address.
//
//   headline "SR HR at Estarta Solutions", location "Egypt" → "SR HR at Estarta Solutions · Egypt"
//   headline only                                           → "SR HR at Estarta Solutions"
//   neither                                                 → "https://www.linkedin.com/in/nada"
function About({ lead }: { lead: Lead }) {
	const known = [lead.headline, lead.location].filter((part) => part !== null);
	if (known.length === 0) {
		return <p className="truncate font-mono text-body-sm text-mute">{lead.linkedinUrl}</p>;
	}
	return (
		<p dir="auto" className="truncate text-body-sm text-mute">
			{known.join(" · ")}
		</p>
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
