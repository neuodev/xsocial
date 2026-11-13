import { Avatar, Button, Chip, GrowingText, IconButton, More, Skeleton } from "@xsocial/ui";
import {
	Archive,
	ArchiveRestore,
	ExternalLink,
	NotebookPen,
	Plus,
	Search,
	Trash2,
} from "lucide-react";
import { startTransition, useEffect, useOptimistic, useRef, useState } from "react";

import {
	type Added,
	api,
	attempt,
	type Lead,
	type LeadCounts,
	type LeadsQuery,
	type Member,
	type Org,
} from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import {
	allToggled,
	applied,
	type Change,
	type Changes,
	changed,
	pickedAmong,
	toggled,
	UNCHANGED,
} from "@/components/leads/filter";
import { LeadNotes } from "@/components/leads/notes";
import { AssignTo, Owner } from "@/components/leads/owner";
import {
	ALL,
	bandTabs,
	noneText,
	sameTab,
	type Tab,
	type TabData,
	TabSchema,
	tabDetail,
	tierTabs,
} from "@/components/leads/tabs";
import { LeadProfile } from "@/components/profile/profile";
import { bareUrl, count, date, leadLabel, plural, shortDate } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { useFrame } from "@/hooks/frame";
import { type Pages, usePages } from "@/hooks/pages";
import { useRemembered } from "@/hooks/remembered";
import { useSettled } from "@/hooks/settled";
import { useShowing } from "@/showing";

// How many leads a page holds: about a screen and a half of rows.
const PAGE = 50;

// How long typing must pause before the search is asked of the native side.
const SETTLE_MS = 300;

// The Leads screen, as a Linear list view across the panel: under the bar, the tier tabs (and a
// band of importance within Active and Quiet) as small chips, with a search at the right; then
// one dense row per lead, under a header saying how many the tab holds and what it is, which
// picks them all. The list shows the leads in the order a run checks them, a page at a time as it
// scrolls, paged by cursor (hooks/pages.ts), and loaded again, with the tabs' counts, whenever
// the app says something changed. Its first row adds leads: LinkedIn profiles, pasted.
//
//   (All 1,332) (Fresh 1,165) (Active 162) (Quiet 5) (Dormant 0)        [🔍 Search leads ]
//   ──────────────────────────────────────────────────────────────────────────────────────
//   +   Add LinkedIn profiles…
//   ☐  1,332 leads   Every lead. In the order a run checks them.
//   ☐  (AS) Ahmed Salah   Senior Technical Recruiter · Giza       (M)   Oct 11
//   ☐  (KD) karim-dimitry  https://www.linkedin.com/in/karim-dimitry (M)   Oct 11
//
// A row opens the lead's profile (profile/profile.tsx) in the screen's place; its box, shown on
// hover or once any is picked, picks it, to remove several at once, or for an admin to give to a
// member. The list stays mounted beneath a profile, only hidden, so Back finds it as it was
// left: the same search, tab, pages loaded and selection, scrolled back to where it was. The tab
// is remembered, so the app reopens on it (hooks/remembered.ts); a profile is not: Leads, from the
// sidebar or as the app reopens, always opens on the list.
//
// `org` is null while the server is out of reach and the org unknown: no owners show then.
export function Leads({ org }: { org: Org | null }) {
	const [members] = useCommand(() => membersOf(org), org === null ? "" : org.id);
	const team: Team = { org, members };
	const [text, setText] = useState("");
	const [tab, setTab] = useRemembered("leads", TabSchema, ALL);
	// Whether the Archived tab is open, in the tier tabs' place; not remembered, as a profile is
	// not: Leads always reopens on the list.
	const [archived, setArchived] = useState(false);
	const [opened, setOpened] = useState<string | null>(null);
	const returnTo = useRef(0);
	const search = useSettled(text.trim(), SETTLE_MS);
	const query: LeadsQuery = { search, ...tab };
	const key = JSON.stringify({ ...query, archived });
	const [leads, more, reload] = usePages(
		async (cursor) => {
			const page = await pageOf({ query, archived, cursor });
			return { items: page.leads, next: page.next, total: page.total };
		},
		key,
		(lead) => lead.id,
	);
	const [counts] = useCommand(() => api.countLeads(search), search);
	const [stored] = useCommand(() => archivedTotal(search), search);
	const { scroller } = useFrame();

	// A profile opens at its top; the list comes back where it was left. The screen scrolls in
	// its panel, not the window (frame.tsx).
	useEffect(() => {
		scroller?.scrollTo(0, opened === null ? returnTo.current : 0);
	}, [opened, scroller]);

	function open(leadId: string) {
		if (scroller !== null) returnTo.current = scroller.scrollTop;
		setOpened(leadId);
	}

	// A lead asked for from elsewhere (found in the spotlight) opens its profile (showing.ts).
	useShowing("leads", open);

	return (
		<>
			<div hidden={opened !== null} className="flex flex-col">
				<div className="flex flex-wrap items-center gap-2 border-hairline border-b px-6 py-2.5">
					<Tabs
						counts={counts}
						stored={stored}
						open={tab}
						archived={archived}
						onOpen={(next) => {
							setTab(next);
							setArchived(false);
						}}
						onArchived={() => setArchived(true)}
					/>
					<SearchBox text={text} onChange={setText} />
				</div>
				<AddRow />
				<LeadList
					key={key}
					leads={leads}
					query={query}
					archived={archived}
					team={team}
					onOpen={open}
					onMore={more}
					reload={reload}
				/>
			</div>
			<Opened leadId={opened} onBack={() => setOpened(null)} />
		</>
	);
}

// A page of the leads the screen lists, from the lead `cursor` on: those on the list matching
// the search and tab, in the order a run checks them; or, under Archived, the archived ones
// matching the search, oldest added first.
function pageOf({
	query,
	archived,
	cursor,
}: {
	query: LeadsQuery;
	archived: boolean;
	cursor: string | null;
}) {
	if (archived) return api.archivedLeads(query.search, cursor);
	return api.listLeads({ ...query, cursor, limit: PAGE });
}

// How many archived leads match `search`, for the Archived chip: its first page's `total`,
// which counts every page (a page of 50 leads at most read along with it).
async function archivedTotal(search: string): Promise<number> {
	const page = await api.archivedLeads(search, null);
	return page.total;
}

// The profile of the lead opened; nothing while none is.
function Opened({ leadId, onBack }: { leadId: string | null; onBack: () => void }) {
	if (leadId === null) return null;
	return <LeadProfile leadId={leadId} onBack={onBack} />;
}

// The tier tabs, then the band tabs of the tier open (Active and Quiet only), as one row of
// chips (tabs.ts), shown while their counts load, without them; then, after a hairline,
// Archived, the leads put aside, with how many match the search (`stored`). While Archived is
// open, no tier is, and no band shows.
//
//   (All 1,332) (Fresh 1,165) (Active 167) (Quiet 0) (Dormant 0) │ (All 167) (High 10) … │ (Archived 4)
function Tabs({
	counts,
	stored,
	open,
	archived,
	onOpen,
	onArchived,
}: {
	counts: Loaded<LeadCounts>;
	stored: Loaded<number>;
	open: Tab;
	archived: boolean;
	onOpen: (tab: Tab) => void;
	onArchived: () => void;
}) {
	const counted = countsOf(counts);
	const tier: Tab | null = archived ? null : open;
	return (
		<nav aria-label="Tiers" className="flex flex-wrap items-center gap-1">
			<Chips tabs={tierTabs(counted)} open={tierOpen(tier)} onOpen={onOpen} />
			<Bands tabs={bandTabs(counted, tier?.tier ?? null)} open={tier} onOpen={onOpen} />
			<span aria-hidden="true" className="mx-1.5 h-4 w-px bg-hairline" />
			<Chip label="Archived" count={storedCount(stored)} active={archived} onClick={onArchived} />
		</nav>
	);
}

// The Archived chip's count once read; none while it loads, or when reading it failed.
function storedCount(stored: Loaded<number>): number | null {
	if (stored.state !== "ready") return null;
	return stored.data;
}

// The tier tab open, its band aside, as the tier chips compare it; none under Archived.
function tierOpen(tab: Tab | null): Tab | null {
	if (tab === null) return null;
	return { ...tab, importance: null };
}

// The bands of the tier open, after a hairline; nothing for a tier without them, or none open.
function Bands({
	tabs,
	open,
	onOpen,
}: {
	tabs: TabData[];
	open: Tab | null;
	onOpen: (tab: Tab) => void;
}) {
	if (tabs.length === 0) return null;
	return (
		<>
			<span aria-hidden="true" className="mx-1.5 h-4 w-px bg-hairline" />
			<Chips tabs={tabs} open={open} onOpen={onOpen} />
		</>
	);
}

// The counts once loaded; null meanwhile, and when they failed (their toast says why).
function countsOf(counts: Loaded<LeadCounts>): LeadCounts | null {
	if (counts.state !== "ready") return null;
	return counts.data;
}

// A row of tab chips, the one `open` active; none is under Archived (`open` null).
function Chips({
	tabs,
	open,
	onOpen,
}: {
	tabs: TabData[];
	open: Tab | null;
	onOpen: (tab: Tab) => void;
}) {
	return (
		<>
			{tabs.map((tab) => (
				<Chip
					key={tab.label}
					label={tab.label}
					count={tab.count}
					active={open !== null && sameTab(tab.tab, open)}
					onClick={() => onOpen(tab.tab)}
				/>
			))}
		</>
	);
}

// Finds leads as you type, by every word in their name, headline, location or profile address;
// asked of the native side once the typing pauses.
function SearchBox({ text, onChange }: { text: string; onChange: (text: string) => void }) {
	return (
		<div className="relative ms-auto w-60">
			<Search
				aria-hidden="true"
				className="pointer-events-none absolute start-2.5 top-1/2 size-4 -translate-y-1/2 text-mute"
			/>
			<input
				type="search"
				aria-label="Search leads"
				autoComplete="off"
				value={text}
				onChange={(event) => onChange(event.currentTarget.value)}
				placeholder="Search leads"
				className="h-8 w-full rounded-sm border border-hairline bg-transparent ps-8 pe-2 text-body-md text-ink placeholder:text-faint focus:border-mute focus:outline-none"
			/>
		</div>
	);
}

// The list's first row, quiet, as Refs' "+ Add a link or a quote…": LinkedIn profiles to
// monitor, added with Enter. Several pasted at once, separated by spaces or commas, are all
// added: the native side splits them. What came of it shows under it, about what was just typed:
// "Added 3 leads.", and which lines were not profiles or are on the blocklist.
function AddRow() {
	const [text, setText] = useState("");
	const [result, setResult] = useState<Added | null>(null);

	async function add() {
		if (text.trim() === "") return;
		await attempt(async () => {
			setResult(await api.addLeads(text));
			setText("");
		});
	}

	return (
		<div className="border-hairline border-b">
			<div className="flex h-11 items-center gap-3 px-6 text-mute focus-within:bg-hairline-soft hover:bg-hairline-soft">
				<Plus aria-hidden="true" className="size-4 shrink-0" />
				<GrowingText
					value={text}
					onChange={(next) => {
						setText(next);
						setResult(null);
					}}
					label="Add LinkedIn profiles"
					placeholder="Add LinkedIn profiles… (paste one or several, and press Enter)"
					singleLine
					onSubmit={add}
					onCancel={() => setText("")}
					className="text-body-md text-ink"
				/>
			</div>
			<AddResult result={result} />
		</div>
	);
}

// "Added 3 leads." and, when some lines were not profiles or are on the blocklist, which ones.
function AddResult({ result }: { result: Added | null }) {
	if (result === null) return null;
	return (
		<p className="px-6 pb-2.5 ps-13 text-body-sm text-body">
			Added {plural(result.leads.length, "lead", "leads")}.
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

// The org the leads are in, with the user's role in it (null while unknown), and its members, who
// own the leads.
type Team = { org: Org | null; members: Loaded<Member[]> };

// The org's members; none while the org is unknown.
async function membersOf(org: Org | null): Promise<Member[]> {
	if (org === null) return [];
	return api.orgMembers(org.id);
}

type LeadListProps = {
	leads: Loaded<Pages<Lead>>;
	query: LeadsQuery;
	// Whether the Archived tab is open: the archived leads, the search alone narrowing them.
	archived: boolean;
	team: Team;
	onOpen: (leadId: string) => void;
	onMore: (cursor: string) => void;
	// Loads the list again, settling once it has: what a row's change holds out for.
	reload: () => Promise<void>;
};

// The list's state, then the list; an empty tab says what it would hold. Keyed by the search and
// tab, so a new one starts the list afresh, nothing picked.
function LeadList({ leads, query, archived, team, onOpen, onMore, reload }: LeadListProps) {
	if (leads.state === "loading") return <ListSkeleton />;
	if (leads.state === "failed") return <Unavailable what="the leads" />;
	if (leads.data.total === 0) return <None text={emptyText(query, archived)} />;
	return (
		<Monitored
			leads={leads.data}
			query={query}
			archived={archived}
			team={team}
			onOpen={onOpen}
			onMore={onMore}
			reload={reload}
		/>
	);
}

// What an empty tab says: the tier tab's text (tabs.ts, `noneText`), or Archived's.
//
// | search, tab       | text                                 |
// | ----------------- | ------------------------------------ |
// | "", archived      | "No archived leads."                 |
// | "omar", archived  | "No archived leads match “omar”."    |
// | "", all           | "No leads yet."                      |
function emptyText(query: LeadsQuery, archived: boolean): string {
	if (!archived) return noneText(query.search, query);
	if (query.search === "") return "No archived leads.";
	return `No archived leads match “${query.search}”.`;
}

// What the list's buttons do to leads, by id: archive them (unarchive them under Archived), and
// delete them; each picked one done with leaves the selection.
type Moves = { shelve: (ids: string[]) => void; remove: (ids: string[]) => void };

type MonitoredProps = {
	leads: Pages<Lead>;
	query: LeadsQuery;
	archived: boolean;
	team: Team;
	onOpen: (leadId: string) => void;
	onMore: (cursor: string) => void;
	reload: () => Promise<void>;
};

// The leads matching the search and tab, loaded so far, under their header, with a selection to
// archive (or, under Archived, unarchive) or delete several at once, or for an admin to give to
// a member, and the next page's skeleton at the end, which asks for it as it scrolls near (More).
//
// The selection holds ids; the header counts, archives, deletes and assigns only the picked
// leads loaded (filter.ts), so a lead never changes out of sight. Every move is optimistic: the
// leads archived, unarchived or deleted leave the list and the selection at once, those assigned
// show their new owner at once, each held until the list loads again (`reload`), which puts back
// what the server refused. The leads assigned stay picked.
function Monitored({ leads, query, archived, team, onOpen, onMore, reload }: MonitoredProps) {
	const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
	const [changes, change] = useOptimistic<Changes, Change>(UNCHANGED, changed);
	const shown = applied(leads.items, changes);
	const picked = pickedAmong(shown, selected);

	// Hides the leads `ids` and drops them from the selection at once, as they leave the tab, then
	// does `action` to them and holds that until the list loads again.
	function leave(action: (ids: string[]) => Promise<number>, ids: string[]) {
		setSelected((now) => new Set([...now].filter((id) => !ids.includes(id))));
		startTransition(async () => {
			change({ kind: "gone", ids });
			await attempt(() => action(ids));
			await reload();
		});
	}

	const moves: Moves = {
		shelve: (ids) => leave(shelving(archived), ids),
		remove: (ids) => leave(api.removeLeads, ids),
	};

	// Shows the picked leads as `owner`'s at once, gives them, then holds until the list loads.
	function assign(owner: string) {
		const ids = picked.map((lead) => lead.id);
		startTransition(async () => {
			change({ kind: "given", ids, owner });
			await attempt(() => api.assignLeads({ ids, owner }));
			await reload();
		});
	}

	return (
		<div className="flex flex-col">
			<Header
				shown={shown}
				total={leads.total}
				query={query}
				archived={archived}
				picked={picked}
				team={team}
				onToggleAll={() => setSelected(allToggled(shown, selected))}
				moves={moves}
				onAssign={assign}
			/>
			<Rows
				shown={shown}
				none={emptyText(query, archived)}
				archived={archived}
				selected={selected}
				members={team.members}
				admin={team.org?.role === "admin"}
				reload={reload}
				onOpen={onOpen}
				onToggle={(id) => setSelected(toggled(selected, id))}
				moves={moves}
			/>
			<More next={leads.next} onMore={onMore}>
				<RowSkeleton />
			</More>
		</div>
	);
}

// What putting leads aside does in the tab open: archive them from the list; unarchive them
// under Archived.
function shelving(archived: boolean): (ids: string[]) => Promise<number> {
	if (archived) return api.unarchiveLeads;
	return api.archiveLeads;
}

type HeaderProps = {
	shown: Lead[];
	total: number | null;
	query: LeadsQuery;
	archived: boolean;
	picked: Lead[];
	team: Team;
	onToggleAll: () => void;
	moves: Moves;
	onAssign: (owner: string) => void;
};

// The list's header, Linear's group row: a box picking every lead loaded so far (or none), how
// many leads match, and what the tab holds, in grey; once some are picked, how many, and the
// buttons that archive (unarchive, under Archived) and delete them together and, for an admin,
// the menu that gives them to a member.
//
//   ☐  1,332 leads   Every lead. In the order a run checks them.
//   ☑  3 selected                         (Assign to… ▾) (🗄 Archive 3) (🗑 Delete 3)
function Header({
	shown,
	total,
	query,
	archived,
	picked,
	team,
	onToggleAll,
	moves,
	onAssign,
}: HeaderProps) {
	const ids = picked.map((lead) => lead.id);
	const all = shown.length > 0 && picked.length === shown.length;
	return (
		<div className="sticky top-0 z-10 flex h-10 items-center gap-3 border-hairline border-b bg-hairline-soft px-6">
			<input
				type="checkbox"
				aria-label="Select all leads loaded"
				checked={all}
				disabled={shown.length === 0}
				onChange={onToggleAll}
				className="size-3.5 shrink-0 accent-primary"
			/>
			<Counted total={total} picked={picked.length} query={query} archived={archived} />
			<div className="ms-auto flex items-center gap-2">
				<AssignTo
					org={team.org}
					members={team.members}
					picked={picked.length}
					onAssign={onAssign}
				/>
				<ShelvePicked
					picked={picked.length}
					archived={archived}
					onShelve={() => moves.shelve(ids)}
				/>
				<RemovePicked picked={picked.length} onRemove={() => moves.remove(ids)} />
			</div>
		</div>
	);
}

// "1,332 leads" and what the tab holds, or "3 selected" once some are picked. Without a count,
// only what the tab holds.
function Counted({
	total,
	picked,
	query,
	archived,
}: {
	total: number | null;
	picked: number;
	query: LeadsQuery;
	archived: boolean;
}) {
	if (picked > 0) return <span className="text-label-sm text-ink">{count(picked)} selected</span>;
	return (
		<span className="flex min-w-0 items-baseline gap-2">
			<Total total={total} />
			<span className="truncate text-body-sm text-mute">{listDetail(query, archived)}</span>
		</span>
	);
}

// What the list open holds, as its header says it.
//
//   archived     → "Left out of runs and the review until unarchived. Oldest added first."
//   tier tab all → "Every lead. In the order a run checks them."
function listDetail(query: LeadsQuery, archived: boolean): string {
	if (archived) return "Left out of runs and the review until unarchived. Oldest added first.";
	return `${tabDetail(query)} In the order a run checks them.`;
}

function Total({ total }: { total: number | null }) {
	if (total === null) return null;
	return <span className="shrink-0 text-label-sm text-ink">{leadsText(total)}</span>;
}

// "1 lead", "1,332 leads".
function leadsText(leads: number): string {
	if (leads === 1) return "1 lead";
	return `${count(leads)} leads`;
}

// Archives the picked leads together (unarchives them, under Archived); nothing while none is
// picked.
function ShelvePicked({
	picked,
	archived,
	onShelve,
}: {
	picked: number;
	archived: boolean;
	onShelve: () => void;
}) {
	if (picked === 0) return null;
	return (
		<Button variant="ghost" onClick={onShelve} className="flex items-center gap-1.5">
			<ShelveIcon archived={archived} />
			{shelveLabel(archived)} {count(picked)}
		</Button>
	);
}

// Deletes the picked leads together, their history kept: added again, one comes back with it.
function RemovePicked({ picked, onRemove }: { picked: number; onRemove: () => void }) {
	if (picked === 0) return null;
	return (
		<Button variant="ghost" onClick={onRemove} className="flex items-center gap-1.5">
			<Trash2 aria-hidden="true" className="size-4" />
			Delete {count(picked)}
		</Button>
	);
}

// What putting a lead aside is called in the tab open: Archive, or Unarchive under Archived.
function shelveLabel(archived: boolean): string {
	if (archived) return "Unarchive";
	return "Archive";
}

function ShelveIcon({ archived }: { archived: boolean }) {
	if (archived) return <ArchiveRestore aria-hidden="true" className="size-4" />;
	return <Archive aria-hidden="true" className="size-4" />;
}

type RowsProps = {
	shown: Lead[];
	none: string;
	archived: boolean;
	selected: ReadonlySet<string>;
	members: Loaded<Member[]>;
	// Whether the user is one of the org's admins, who give a lead to another member from its row.
	admin: boolean;
	reload: () => Promise<void>;
	onOpen: (id: string) => void;
	onToggle: (id: string) => void;
	moves: Moves;
};

// The leads loaded; `none` once the last of them left the tab.
function Rows({
	shown,
	none,
	archived,
	selected,
	members,
	admin,
	reload,
	onOpen,
	onToggle,
	moves,
}: RowsProps) {
	if (shown.length === 0) return <None text={none} />;
	return (
		<ul className="divide-y divide-hairline">
			{shown.map((lead) => (
				<LeadRow
					key={lead.id}
					lead={lead}
					archived={archived}
					picked={selected.has(lead.id)}
					picking={selected.size > 0}
					members={members}
					admin={admin}
					reload={reload}
					onOpen={() => onOpen(lead.id)}
					onToggle={() => onToggle(lead.id)}
					onShelve={() => moves.shelve([lead.id])}
					onRemove={() => moves.remove([lead.id])}
				/>
			))}
		</ul>
	);
}

function None({ text }: { text: string }) {
	return <p className="px-6 py-14 text-center text-body-md text-mute">{text}</p>;
}

type LeadRowProps = {
	lead: Lead;
	// Whether it is listed under Archived, where Unarchive takes Archive's place.
	archived: boolean;
	picked: boolean;
	// Whether any lead is picked: every box shows then, not only the hovered one's.
	picking: boolean;
	members: Loaded<Member[]>;
	// Whether the user is one of the org's admins: their owner's disc then opens a menu to give
	// the lead to another member (owner.tsx).
	admin: boolean;
	// Loads the list again: what giving the lead to another holds its new owner's disc out for.
	reload: () => Promise<void>;
	onOpen: () => void;
	onToggle: () => void;
	onShelve: () => void;
	onRemove: () => void;
};

// A lead, as one dense line: a box to pick them (on hover, or once any is picked), their picture
// and name, then what they do in grey, which open their profile page; on hover, their LinkedIn
// profile, their notes (what the user taught Claude about engaging with them, notes.tsx),
// archiving them (unarchiving, under Archived) and deleting them alone; who owns them
// (owner.tsx); and the day they were added. Deleting keeps their history, so adding them back
// later does not show old activity as new.
function LeadRow({
	lead,
	archived,
	picked,
	picking,
	members,
	admin,
	reload,
	onOpen,
	onToggle,
	onShelve,
	onRemove,
}: LeadRowProps) {
	const [notes, setNotes] = useState(false);
	const name = leadLabel(lead);

	return (
		<li className={`group ${picked ? "bg-hairline-soft" : ""}`}>
			<div className="flex h-11 items-center gap-3 px-6 hover:bg-hairline-soft">
				<input
					type="checkbox"
					aria-label={`Select ${name}`}
					checked={picked}
					onChange={onToggle}
					className={`size-3.5 shrink-0 accent-primary transition-opacity focus-visible:opacity-100 group-hover:opacity-100 ${boxShown(picked || picking)}`}
				/>
				<button
					type="button"
					onClick={onOpen}
					className="flex min-w-0 flex-1 cursor-pointer items-center gap-2.5 text-start"
				>
					<Avatar label={name} url={lead.pictureUrl} size="sm" />
					<span dir="auto" className="max-w-[45%] shrink-0 truncate text-body-md text-ink">
						<bdi>{name}</bdi>
					</span>
					<About lead={lead} />
				</button>
				<div className="flex shrink-0 items-center opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
					<IconButton
						label={`${name} on LinkedIn`}
						size="sm"
						icon={<ExternalLink aria-hidden="true" className="size-4" />}
						onClick={() => attempt(() => api.openLinkedin(lead.linkedinUrl))}
					/>
					<IconButton
						label={`Notes about ${name}`}
						size="sm"
						icon={<NotebookPen aria-hidden="true" className="size-4" />}
						aria-expanded={notes}
						onClick={() => setNotes(!notes)}
					/>
					<IconButton
						label={`${shelveLabel(archived)} ${name}`}
						size="sm"
						icon={<ShelveIcon archived={archived} />}
						onClick={onShelve}
					/>
					<IconButton
						label={`Delete ${name}`}
						size="sm"
						icon={<Trash2 aria-hidden="true" className="size-4" />}
						onClick={onRemove}
					/>
				</div>
				<Owner
					leadId={lead.id}
					ownerId={lead.ownerId}
					members={members}
					admin={admin}
					reload={reload}
				/>
				<time
					dateTime={new Date(lead.createdAt).toISOString()}
					title={`Added ${date(lead.createdAt)}`}
					className="w-14 shrink-0 text-end text-body-sm text-mute tabular-nums"
				>
					{shortDate(lead.createdAt)}
				</time>
			</div>
			<Notes open={notes} lead={lead} />
		</li>
	);
}

// A row's box: shown once any lead is picked; otherwise only while the row is hovered.
function boxShown(picking: boolean): string {
	if (picking) return "opacity-100";
	return "opacity-0";
}

// What a lead does and where, in grey after their name, as the page they were added from showed
// it, else their profile's address.
//
//   headline "SR HR at Estarta Solutions", location "Egypt" → "SR HR at Estarta Solutions · Egypt"
//   headline only                                           → "SR HR at Estarta Solutions"
//   neither                                                 → "linkedin.com/in/nada"
function About({ lead }: { lead: Lead }) {
	const known = [lead.headline, lead.location].filter((part) => part !== null);
	if (known.length === 0) {
		return (
			<span className="min-w-0 truncate text-body-sm text-faint">{bareUrl(lead.linkedinUrl)}</span>
		);
	}
	return (
		<span dir="auto" className="min-w-0 truncate text-body-sm text-mute">
			{known.join(" · ")}
		</span>
	);
}

function Notes({ open, lead }: { open: boolean; lead: Lead }) {
	if (!open) return null;
	return (
		<div className="px-6 pb-3 ps-13">
			<div className="max-w-xl rounded-sm bg-hairline-soft px-3 py-2.5">
				<LeadNotes lead={lead} />
			</div>
		</div>
	);
}

// A few rows' shape while they load.
function ListSkeleton() {
	return (
		<div className="divide-y divide-hairline">
			<span className="sr-only">Loading leads</span>
			<RowSkeleton />
			<RowSkeleton />
			<RowSkeleton />
		</div>
	);
}

function RowSkeleton() {
	return (
		<div className="flex h-11 items-center gap-3 px-6">
			<Skeleton className="size-6 rounded-full" />
			<Skeleton className="h-4 w-40" />
			<Skeleton className="h-4 w-1/3" />
			<Skeleton className="ms-auto h-4 w-12" />
		</div>
	);
}
