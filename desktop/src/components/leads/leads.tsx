import { Avatar, Button, IconButton, Page, Pill, Sentinel, Skeleton } from "@xsocial/ui";
import { ExternalLink, NotebookPen, Search, Trash2 } from "lucide-react";
import { type FormEvent, useEffect, useRef, useState } from "react";

import {
	type Added,
	api,
	attempt,
	type Lead,
	type LeadCounts,
	type LeadPage,
	type LeadsQuery,
} from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { allToggled, pickedAmong, toggled } from "@/components/leads/filter";
import { LeadNotes } from "@/components/leads/notes";
import { loadedLeads, nextOffset, PAGE, without } from "@/components/leads/pages";
import {
	ALL,
	bandTabs,
	noneText,
	sameTab,
	type Tab,
	type TabData,
	tabDetail,
	tierTabs,
} from "@/components/leads/tabs";
import { LeadProfile } from "@/components/profile/profile";
import { count, date, leadLabel, plural } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { useSettled } from "@/hooks/settled";

// How long typing must pause before the search is asked of the native side.
const SETTLE_MS = 300;

// The Leads screen: paste LinkedIn profiles to monitor, find someone among the monitored, open
// a tier (and a band of importance within it) as a tab, pick one or several to remove at once.
// The list shows the leads in the order a run checks them, a page at a time: the first page of
// those matching the search and tab, reloaded whenever something changes, and the rest as it
// scrolls (Monitored). The tabs' counts follow the search.
//
// A lead's name opens their profile (profile/profile.tsx) in the screen's place. The list stays
// mounted beneath it, only hidden, so Back finds it as it was left: the same search, tab, pages
// loaded and selection, scrolled back to where it was.
export function Leads() {
	const [text, setText] = useState("");
	const [tab, setTab] = useState<Tab>(ALL);
	const [opened, setOpened] = useState<string | null>(null);
	const returnTo = useRef(0);
	const search = useSettled(text.trim(), SETTLE_MS);
	const query: LeadsQuery = { search, ...tab };
	const key = JSON.stringify(query);
	const [first, reload] = useCommand(
		() => api.listLeads({ ...query, offset: 0, limit: PAGE }),
		key,
	);
	const [counts, recount] = useCommand(() => api.countLeads(search), search);

	// A profile opens at its top; the list comes back where it was left.
	useEffect(() => {
		window.scrollTo(0, opened === null ? returnTo.current : 0);
	}, [opened]);

	function changed() {
		reload();
		recount();
	}

	function open(leadId: string) {
		returnTo.current = window.scrollY;
		setOpened(leadId);
	}

	return (
		<>
			<div hidden={opened !== null}>
				<Page title="Leads">
					<AddForm onAdded={changed} />
					<div className="flex flex-col gap-3">
						<SearchBox text={text} onChange={setText} />
						<Tabs counts={counts} open={tab} onOpen={setTab} />
						<LeadList key={key} first={first} query={query} onOpen={open} onRemoved={changed} />
					</div>
				</Page>
			</div>
			<Opened leadId={opened} onBack={() => setOpened(null)} />
		</>
	);
}

// The profile of the lead opened; nothing while none is.
function Opened({ leadId, onBack }: { leadId: string | null; onBack: () => void }) {
	if (leadId === null) return null;
	return <LeadProfile leadId={leadId} onBack={onBack} />;
}

// The tier tabs, the band tabs of the tier open (Active and Quiet only), and what the tab open
// holds (tabs.ts). The tabs show while their counts load, without them.
//
//   (All 1,332) (Fresh 1,165) (Active 167) (Quiet 0) (Dormant 0)
//   (All 167) (High 10) (Medium 49) (Other 108)
//   Posted in the last 14 days, with a post of high importance in the last 60 days. In the order
//   a run checks them.
function Tabs({
	counts,
	open,
	onOpen,
}: {
	counts: Loaded<LeadCounts>;
	open: Tab;
	onOpen: (tab: Tab) => void;
}) {
	const counted = countsOf(counts);
	return (
		<div className="flex flex-col gap-2">
			<TabRow tabs={tierTabs(counted)} open={{ ...open, importance: null }} onOpen={onOpen} />
			<TabRow tabs={bandTabs(counted, open.tier)} open={open} onOpen={onOpen} />
			<p className="text-body-sm text-mute">{tabDetail(open)} In the order a run checks them.</p>
		</div>
	);
}

// The counts once loaded; null meanwhile, and when they failed (their toast says why).
function countsOf(counts: Loaded<LeadCounts>): LeadCounts | null {
	if (counts.state !== "ready") return null;
	return counts.data;
}

// One row of tabs; nothing for none.
function TabRow({
	tabs,
	open,
	onOpen,
}: {
	tabs: TabData[];
	open: Tab;
	onOpen: (tab: Tab) => void;
}) {
	if (tabs.length === 0) return null;
	return (
		<div className="flex flex-wrap gap-2">
			{tabs.map((tab) => (
				<TabPill key={tab.label} tab={tab} open={open} onOpen={onOpen} />
			))}
		</div>
	);
}

function TabPill({ tab, open, onOpen }: { tab: TabData; open: Tab; onOpen: (tab: Tab) => void }) {
	return (
		<Pill
			label={tab.label}
			count={pillCount(tab.count)}
			active={sameTab(tab.tab, open)}
			onClick={() => onOpen(tab.tab)}
		/>
	);
}

// A pill's count, none while not counted: Pill takes undefined for none.
function pillCount(value: number | null): number | undefined {
	if (value === null) return undefined;
	return value;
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

type LeadListProps = {
	first: Loaded<LeadPage>;
	query: LeadsQuery;
	onOpen: (leadId: string) => void;
	onRemoved: () => void;
};

// The first page's state, then the list; an empty tab says what it would hold. Keyed by the
// search and tab, so a new one starts the list afresh: its first page only, nothing picked.
function LeadList({ first, query, onOpen, onRemoved }: LeadListProps) {
	if (first.state === "loading") return <ListSkeleton />;
	if (first.state === "failed") return <Unavailable what="the leads" />;
	if (first.data.total === 0) return <None text={noneText(query.search, query)} />;
	return <Monitored first={first.data} query={query} onOpen={onOpen} onRemoved={onRemoved} />;
}

type MonitoredProps = {
	first: LeadPage;
	query: LeadsQuery;
	onOpen: (leadId: string) => void;
	onRemoved: () => void;
};

// The leads matching the search and tab, a page at a time, with a selection to remove several
// at once.
//
// The first page comes from above, reloaded whenever something changes; the pages after it load
// here as the end of the list scrolls near (More), each from where the leads loaded so far end
// (pages.ts). A page already asked for is not asked again while it is on its way; one that failed
// (its toast says why) is asked again when the end comes back into view.
//
// The selection holds ids; the toolbar counts and removes only the picked leads loaded
// (filter.ts), so a lead is never removed out of sight.
function Monitored({ first, query, onOpen, onRemoved }: MonitoredProps) {
	const [more, setMore] = useState<LeadPage[]>([]);
	const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
	const asked = useRef<number | null>(null);
	const pages = [first, ...more];
	const shown = loadedLeads(pages);
	const picked = pickedAmong(shown, selected);

	async function loadMore(offset: number) {
		if (asked.current === offset) return;
		asked.current = offset;
		const loaded = await attempt(async () => {
			const page = await api.listLeads({ ...query, offset, limit: PAGE });
			setMore((pages) => [...pages, page]);
		});
		if (!loaded) asked.current = null;
	}

	async function remove(ids: string[]) {
		await attempt(() => api.removeLeads(ids));
		setMore((loaded) => without(loaded, ids));
		setSelected((now) => new Set([...now].filter((id) => !ids.includes(id))));
		onRemoved();
	}

	return (
		<div className="rounded-md border border-hairline bg-canvas-elevated">
			<Toolbar
				shown={shown}
				total={first.total}
				picked={picked}
				onToggleAll={() => setSelected(allToggled(shown, selected))}
				onRemove={() => remove(picked.map((lead) => lead.id))}
			/>
			<Rows
				shown={shown}
				none={noneText(query.search, query)}
				selected={selected}
				onOpen={onOpen}
				onToggle={(id) => setSelected(toggled(selected, id))}
				onRemove={(id) => remove([id])}
			/>
			<More next={nextOffset(pages)} onMore={loadMore} />
		</div>
	);
}

// The end of the list while leads are left to load: the next rows' skeleton, which asks for them
// as it scrolls near. Keyed by where the next page starts, so it asks afresh after each page.
// Nothing once every lead is loaded.
function More({ next, onMore }: { next: number | null; onMore: (offset: number) => void }) {
	if (next === null) return null;
	return (
		<Sentinel key={next} onVisible={() => onMore(next)}>
			<div className="flex flex-col gap-2 border-t border-hairline px-5 py-3">
				<Skeleton className="h-14 w-full" label="Loading more leads" />
				<Skeleton className="h-14 w-full" />
			</div>
		</Sentinel>
	);
}

// Finds leads as you type, by every word in their name, headline, location or profile address;
// asked of the native side once the typing pauses.
function SearchBox({ text, onChange }: { text: string; onChange: (text: string) => void }) {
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
				value={text}
				onChange={(event) => onChange(event.currentTarget.value)}
				placeholder="Search by name, headline, location or profile"
				className="h-8 w-full rounded-sm border border-hairline bg-canvas-elevated ps-9 pe-3 text-body-md text-ink placeholder:text-faint"
			/>
		</div>
	);
}

type ToolbarProps = {
	shown: Lead[];
	total: number;
	picked: Lead[];
	onToggleAll: () => void;
	onRemove: () => void;
};

// Above the rows: a box picking every lead loaded so far (or none), how many leads match the
// search, or how many are picked, and, once some are picked, the button that removes them
// together.
function Toolbar({ shown, total, picked, onToggleAll, onRemove }: ToolbarProps) {
	const all = shown.length > 0 && picked.length === shown.length;
	return (
		<div className="flex h-12 items-center gap-3 border-b border-hairline px-5">
			<input
				type="checkbox"
				aria-label="Select all leads loaded"
				checked={all}
				disabled={shown.length === 0}
				onChange={onToggleAll}
				className="size-4 accent-primary"
			/>
			<Count total={total} picked={picked.length} />
			<RemovePicked picked={picked.length} onRemove={onRemove} />
		</div>
	);
}

// "1,332 leads", every lead matching the search however many are loaded, or "50 selected" once
// some are picked.
function Count({ total, picked }: { total: number; picked: number }) {
	if (picked === 0) {
		return <span className="text-body-sm text-mute">{leadsText(total)}</span>;
	}
	return <span className="text-label-sm text-ink">{count(picked)} selected</span>;
}

// "1 lead", "1,332 leads".
function leadsText(leads: number): string {
	if (leads === 1) return "1 lead";
	return `${count(leads)} leads`;
}

function RemovePicked({ picked, onRemove }: { picked: number; onRemove: () => void }) {
	if (picked === 0) return null;
	return (
		<Button variant="ghost" onClick={onRemove} className="ms-auto flex items-center gap-1.5">
			<Trash2 aria-hidden="true" className="size-4" />
			Remove {count(picked)}
		</Button>
	);
}

type RowsProps = {
	shown: Lead[];
	none: string;
	selected: ReadonlySet<string>;
	onOpen: (id: string) => void;
	onToggle: (id: string) => void;
	onRemove: (id: string) => void;
};

// The leads loaded; `none` once the last of them was removed.
function Rows({ shown, none, selected, onOpen, onToggle, onRemove }: RowsProps) {
	if (shown.length === 0) return <None text={none} />;
	return (
		<ul className="divide-y divide-hairline">
			{shown.map((lead) => (
				<LeadRow
					key={lead.id}
					lead={lead}
					picked={selected.has(lead.id)}
					onOpen={() => onOpen(lead.id)}
					onToggle={() => onToggle(lead.id)}
					onRemove={() => onRemove(lead.id)}
				/>
			))}
		</ul>
	);
}

function None({ text }: { text: string }) {
	return <p className="px-5 py-8 text-center text-body-md text-mute">{text}</p>;
}

type LeadRowProps = {
	lead: Lead;
	picked: boolean;
	onOpen: () => void;
	onToggle: () => void;
	onRemove: () => void;
};

// A lead with a box to pick them, their name, which opens their profile page, and three icon
// buttons: their LinkedIn profile, their notes (what the user taught Claude about engaging with
// them, notes.tsx) and removing them alone. Removing keeps their history, so adding them back
// later does not show old activity as new.
function LeadRow({ lead, picked, onOpen, onToggle, onRemove }: LeadRowProps) {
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
						onClick={onOpen}
					>
						<bdi>{name}</bdi>
					</button>
					<About lead={lead} />
				</div>
				<span className="ms-auto shrink-0 text-body-sm text-mute">
					Added {date(lead.createdAt)}
				</span>
				<IconButton
					label={`${name} on LinkedIn`}
					icon={<ExternalLink aria-hidden="true" className="size-4" />}
					onClick={() => attempt(() => api.openLinkedin(lead.linkedinUrl))}
				/>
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
