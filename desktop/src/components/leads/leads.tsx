import {
	type LeadId,
	LeadIdSchema,
	type SubjectTag,
	type SubjectTagId,
	type UserId,
} from "@xsocial/common";
import {
	Avatar,
	Button,
	FilterBar,
	type FilterGroup,
	FilterMenu,
	Find,
	HiddenByFilters,
	IconButton,
	More,
	type MultiFilterGroup,
	Skeleton,
} from "@xsocial/ui";
import {
	Archive,
	ArchiveRestore,
	Building2,
	ChartNoAxesColumnIncreasing,
	CircleUserRound,
	ExternalLink,
	Gauge,
	NotebookPen,
	Plus,
	Tag,
	Trash2,
} from "lucide-react";
import { startTransition, useEffect, useOptimistic, useRef, useState } from "react";
import { z } from "zod";

import {
	api,
	BANDS,
	type Band,
	type Lead,
	type LeadCounts,
	type LeadsQuery,
	type Member,
	type Org,
	type TagFilter,
	TIERS,
	type Tier,
	toastFailure,
} from "@/api";
import type { Topic } from "@/changes";
import { Unavailable } from "@/components/common/unavailable";
import { BarActions } from "@/components/frame";
import { AddLeads } from "@/components/leads/add";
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
	type Tab,
	type TabData,
	TabSchema,
	tabDetail,
	tierTabs,
} from "@/components/leads/tabs";
import {
	matchedCompanyTags,
	NO_TAGS,
	type PickedTags,
	PickedTagsSchema,
	tagFilterOf,
	tagsDetail,
} from "@/components/leads/tagged";
import { LeadProfile } from "@/components/profile/profile";
import { Tags, tagByIdOf } from "@/components/tagging/pills";
import { bareUrl, count, date, leadLabel, shortDate } from "@/format";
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

/**
 * What the leads listed and counted by tier and band hold, as topics: the leads themselves, their
 * owners and tags ("leads"); and the order a run checks them in, which their tiers and bands
 * follow: the tags' ranks ("tags"), when each was last checked and what it posted ("runs"), and
 * how important its posts were judged, as their proposals were written or by hand ("proposals",
 * "activities"); and the tags of the companies they work at, which the company-tag filter
 * keeps them by ("companies"). What is scheduled or done on their posts shows nowhere on the
 * list.
 */
const LEAD_LIST_TOPICS: readonly Topic[] = [
	"leads",
	"tags",
	"companies",
	"runs",
	"proposals",
	"activities",
];

/** Every lead the search finds: no filter applied, what the filters hide is counted from. */
const UNFILTERED: Omit<LeadsQuery, "search"> = {
	tier: null,
	importance: null,
	owner: null,
	tags: null,
	companyTags: null,
};

// Leads, the module's own page, as a Linear list view: in the bar, the find (on ⌘F), the filter
// button (F), holding the status (a tier, or Archived), the band of importance within Active
// and Quiet, the assignee, and the lead's and its companies' tags (`leadFilters`), and Add
// leads; under it, while any filter is applied, Linear's filter bar (@xsocial/ui's
// `FilterBar`); then one dense row per lead under a group header saying how many the tab holds
// and what it is, which picks them all, and under them how many the filters hide (`hiddenOf`). The list shows the leads in the order a run
// checks them, a page at a time as it scrolls, paged by cursor (hooks/pages.ts), and loaded
// again, with the filters' counts, whenever the app says something changed. Add leads opens a
// dialog to paste LinkedIn profiles into (add.tsx).
//
//   Leads                             ╭ 🔍 Find in view… ╮ (≡) (+ Add leads)   ← the find on ⌘F
//   ──────────────────────────────────────────────────────────────────────────────────────
//   ╭ [◔ Status │ is │ Active │ ✕] +                                            Clear ╮
//   ╭ ☐  167 leads   Posted in the last 14 days. In the order a run checks them.       ╮
//      (AS) Ahmed Salah   Senior Technical Recruiter · Giza                  (M)   Oct 11
//                     1,165 leads hidden by filters   Clear Filters ✕
//      (KD) karim-dimitry  linkedin.com/in/karim-dimitry                     (M)   Oct 11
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
	const [members] = useCommand(() => membersOf(org), org === null ? "" : org.id, {
		topics: ["members"],
	});
	const team: Team = { org, members };
	const [text, setText] = useState("");
	const [tab, setTab] = useRemembered("leads", TabSchema, ALL);
	// The member whose leads alone are listed, by their user id; every member's when null.
	const [owner, setOwner] = useRemembered("leads-owner", z.string().nullable(), null);
	const [pickedTags, setPickedTags] = useRemembered("leads-tags", PickedTagsSchema, NO_TAGS);
	const [pickedCompanyTags, setPickedCompanyTags] = useRemembered(
		"leads-company-tags",
		PickedTagsSchema,
		NO_TAGS,
	);
	const [leadTags] = useCommand(() => api.subjectTags("lead"), "lead-tags", { topics: ["tags"] });
	const [companyTags] = useCommand(() => api.subjectTags("company"), "company-tags", {
		topics: ["tags"],
	});
	const names: TagNames = { lead: tagByIdOf(leadTags), company: tagByIdOf(companyTags) };
	// Whether the Archived tab is open, in the tier tabs' place; not remembered, as a profile is
	// not: Leads always reopens on the list.
	const [archived, setArchived] = useState(false);
	const [opened, setOpened] = useState<LeadId | null>(null);
	// Whether the dialog adding leads is open, opened by Add leads in the bar (add.tsx).
	const [adding, setAdding] = useState(false);
	const returnTo = useRef(0);
	const search = useSettled(text.trim(), SETTLE_MS);
	const query: LeadsQuery = {
		search,
		...tab,
		owner,
		tags: tagFilterOf(pickedTags),
		companyTags: tagFilterOf(pickedCompanyTags),
	};
	const key = JSON.stringify({ ...query, archived });
	const [leads, more, reload] = usePages(
		async (cursor) => {
			const page = await pageOf({ query, archived, cursor });
			return { items: page.leads, next: page.next, total: page.total };
		},
		key,
		{ id: (lead) => lead.id, topics: LEAD_LIST_TOPICS },
	);
	const [counts] = useCommand(() => api.countLeads(query), JSON.stringify(query), {
		topics: LEAD_LIST_TOPICS,
	});
	const [stored] = useCommand(() => archivedTotal(search), search, { topics: ["leads"] });
	const [everyone] = useCommand(() => api.countLeads({ ...UNFILTERED, search }), search, {
		topics: LEAD_LIST_TOPICS,
	});
	const { scroller } = useFrame();

	// A profile opens at its top; the list comes back where it was left. The screen scrolls in
	// its panel, not the window (frame.tsx).
	useEffect(() => {
		scroller?.scrollTo(0, opened === null ? returnTo.current : 0);
	}, [opened, scroller]);

	function open(leadId: LeadId) {
		if (scroller !== null) returnTo.current = scroller.scrollTop;
		setOpened(leadId);
	}

	// A lead asked for from elsewhere (found in the spotlight) opens its profile (showing.ts); its
	// id comes on a window event as a plain string, so branded here.
	useShowing("leads", (id) => open(LeadIdSchema.parse(id)));

	// The list's filters: its status (a tier, or Archived), the band within a tier, the assignee,
	// and the lead's and its companies' tags.
	const filters = leadFilters({
		counts: countsOf(counts),
		stored: storedCount(stored),
		tab,
		archived,
		onTab: setTab,
		onArchived: setArchived,
		assignee: { owner, members, onOwner: setOwner },
		tagSets: {
			lead: { tags: leadTags, picked: pickedTags, onPick: setPickedTags },
			company: { tags: companyTags, picked: pickedCompanyTags, onPick: setPickedCompanyTags },
		},
	});

	return (
		<>
			<div hidden={opened !== null} className="flex flex-col pt-2">
				<ListActions
					shown={opened === null}
					text={text}
					onText={setText}
					filters={filters}
					onAdd={() => setAdding(true)}
				/>
				<FilterBar groups={filters} />
				<AddLeads open={adding} onClose={() => setAdding(false)} />
				<LeadList
					key={key}
					leads={leads}
					query={query}
					archived={archived}
					team={team}
					names={names}
					onOpen={open}
					onMore={more}
					reload={reload}
				/>
				<HiddenByFilters hidden={hiddenOf({ everyone, leads, archived })} groups={filters} />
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
function Opened({ leadId, onBack }: { leadId: LeadId | null; onBack: () => void }) {
	if (leadId === null) return null;
	return <LeadProfile leadId={leadId} onBack={onBack} />;
}

// A tier's value in the filter: the tier, or "all".
//
//   { tier: "active", … } → "active"; { tier: null, … } → "all"
function tierValue(tab: Tab): string {
	if (tab.tier === null) return "all";
	return tab.tier;
}

// The tier a filter's value names; null for "all".
function tierOf(value: string): Tier | null {
	const parsed = z.enum(TIERS).safeParse(value);
	if (!parsed.success) return null;
	return parsed.data;
}

// The assignee filter's state: the member picked (null for every member), the org's members,
// and what picking one does.
type Assignee = {
	owner: string | null;
	members: Loaded<Member[]>;
	onOwner: (owner: string | null) => void;
};

/** A tag set's filter state: the org's tags of it, those picked, and what picking does. */
type TagSet = {
	tags: Loaded<SubjectTag[]>;
	picked: PickedTags;
	onPick: (picked: PickedTags) => void;
};

/** The org's lead and company tags by id, to name a row's and the filters' in the header. */
type TagNames = {
	lead: ReadonlyMap<SubjectTagId, SubjectTag>;
	company: ReadonlyMap<SubjectTagId, SubjectTag>;
};

// The list's filters, Linear's (@xsocial/ui's `FilterMenu`, and its bar `FilterBar`): the
// status (`statusGroup`); within Active and Quiet, the band of importance (`bandGroup`); the
// assignee (`assigneeGroup`); and the lead's tags and its companies' (`tagGroup`). Archived
// lists every tier's archived leads, of every member, as the API keeps them: no other filter
// shows under it.
//
//   Active   → Status, Importance, Assignee, Lead tags, Company tags
//   Fresh    → Status, Assignee, Lead tags, Company tags
//   Archived → Status
function leadFilters({
	counts,
	stored,
	tab,
	archived,
	onTab,
	onArchived,
	assignee,
	tagSets,
}: {
	counts: LeadCounts | null;
	stored: number | null;
	tab: Tab;
	archived: boolean;
	onTab: (tab: Tab) => void;
	onArchived: (archived: boolean) => void;
	assignee: Assignee;
	tagSets: { lead: TagSet; company: TagSet };
}): FilterGroup[] {
	const status = statusGroup({ counts, stored, tab, archived, onTab, onArchived });
	if (archived) return [status];
	const band = bandGroup(counts, tab, onTab);
	const owner = assigneeGroup(assignee);
	const leadTags = tagGroup(tagSets.lead, LEAD_TAGS, counts);
	const companyTags = tagGroup(tagSets.company, COMPANY_TAGS, counts);
	return [status, band, owner, leadTags, companyTags].filter((group) => group !== null);
}

/**
 * How a tag set's filter names itself, what it says while the org has none of its tags, and
 * which of the counts counts them.
 */
type TagLook = Pick<MultiFilterGroup, "label" | "icon" | "none"> & {
	counted: (counts: LeadCounts) => Readonly<Record<SubjectTagId, number>>;
};

const LEAD_TAGS: TagLook = {
	label: "Lead tags",
	icon: <Tag />,
	none: "No lead tags yet.",
	counted: (counts) => counts.leadsByTag,
};

const COMPANY_TAGS: TagLook = {
	label: "Company tags",
	icon: <Building2 />,
	none: "No company tags yet.",
	counted: (counts) => counts.leadsByCompanyTag,
};

/**
 * A tag set's filter, each tag counted by how many leads hold it under the other filters; none
 * until the set loads.
 *
 *   Lead tags: Decision maker 7, Champion ✓ 4, Recruiter 0
 */
function tagGroup(
	set: TagSet,
	{ counted, ...look }: TagLook,
	counts: LeadCounts | null,
): MultiFilterGroup | null {
	if (set.tags.state !== "ready") return null;
	return {
		...look,
		options: set.tags.data.map((tag) => ({
			value: tag.id,
			label: tag.name,
			count: heldBy(counts, counted, tag.id),
		})),
		picked: set.picked,
		onPick: (picked) => set.onPick(PickedTagsSchema.parse(picked)),
	};
}

/**
 * How many leads hold a tag: unknown while the counts load; 0 for a tag the counts leave out, as
 * they leave out every tag no lead holds.
 */
function heldBy(
	counts: LeadCounts | null,
	counted: TagLook["counted"],
	id: SubjectTagId,
): number | null {
	if (counts === null) return null;
	return counted(counts)[id] ?? 0;
}

// The status filter, with its counts: a lead's tier (tabs.ts, `tierTabs`) in the order a run
// checks them, or Archived (the leads put aside, left out of runs), with how many archived leads
// match the search (`stored`).
//
//   Status: Any status 1,332, Fresh 1,165, Active 167 ✓, Quiet 5, Dormant 0, Archived 4
function statusGroup({
	counts,
	stored,
	tab,
	archived,
	onTab,
	onArchived,
}: {
	counts: LeadCounts | null;
	stored: number | null;
	tab: Tab;
	archived: boolean;
	onTab: (tab: Tab) => void;
	onArchived: (archived: boolean) => void;
}): FilterGroup {
	return {
		label: "Status",
		icon: <Gauge />,
		all: "all",
		value: archived ? ARCHIVED : tierValue(tab),
		options: [
			...tierTabs(counts).map((each) => ({
				value: tierValue(each.tab),
				label: tierLabel(each),
				count: each.count,
			})),
			{ value: ARCHIVED, label: "Archived", count: stored },
		],
		// Archived picked lists the archived leads; a tier, it whole among the monitored ones, its
		// band a filter apart.
		onChange: (value) => {
			if (value === ARCHIVED) return onArchived(true);
			onTab({ tier: tierOf(value), importance: null });
			onArchived(false);
		},
	};
}

// The band of importance within the tier picked, with its counts; none for a tier without
// bands (Fresh, Dormant) or none picked.
//
//   Active → Importance: Every band 167, High 10, Medium 49, Other 108
function bandGroup(
	counts: LeadCounts | null,
	tab: Tab,
	onTab: (tab: Tab) => void,
): FilterGroup | null {
	const bands = bandTabs(counts, tab.tier);
	if (bands.length === 0) return null;
	return {
		label: "Importance",
		icon: <ChartNoAxesColumnIncreasing />,
		all: "all",
		value: tab.importance ?? "all",
		options: bands.map((each) => ({
			value: each.tab.importance ?? "all",
			label: bandLabel(each),
			count: each.count,
		})),
		onChange: (value) => onTab({ ...tab, importance: bandOf(value) }),
	};
}

// The assignee filter, Linear's: any member, or one, by their name (as their disc names them,
// owner.tsx), the leads they own alone listed (and counted in the status filter); none until the
// members load.
//
//   Assignee: Any assignee, Jane Doe, Omar Kamal ✓
function assigneeGroup({ owner, members, onOwner }: Assignee): FilterGroup | null {
	if (members.state !== "ready") return null;
	return {
		label: "Assignee",
		icon: <CircleUserRound />,
		all: ANYONE,
		value: owner ?? ANYONE,
		options: [
			{ value: ANYONE, label: "Any assignee", count: null },
			...members.data.map((member) => ({
				value: member.userId,
				label: member.name,
				count: null,
			})),
		],
		onChange: (value) => onOwner(value === ANYONE ? null : value),
	};
}

// The assignee filter's value for every member, beside their user ids.
const ANYONE = "anyone";

// The status filter's value for the archived leads, beside the tiers'.
const ARCHIVED = "archived";

// A tier's name in the status filter: its own, or "Any status" for every monitored lead.
function tierLabel(each: TabData): string {
	if (each.tab.tier === null) return "Any status";
	return each.label;
}

// A band's name in the filter: its own, or "Every band" for its tier whole.
function bandLabel(each: TabData): string {
	if (each.tab.importance === null) return "Every band";
	return each.label;
}

// The band a filter's value names; null for "all".
function bandOf(value: string): Band | null {
	const parsed = z.enum(BANDS).safeParse(value);
	if (!parsed.success) return null;
	return parsed.data;
}

// The Archived filter's count once read; none while it loads, or when reading it failed.
function storedCount(stored: Loaded<number>): number | null {
	if (stored.state !== "ready") return null;
	return stored.data;
}

// The counts once loaded; null meanwhile, and when they failed (their toast says why).
function countsOf(counts: Loaded<LeadCounts>): LeadCounts | null {
	if (counts.state !== "ready") return null;
	return counts.data;
}

// The list's actions in the panel's bar, Linear's: the find, hidden until ⌘F (@xsocial/ui's
// `Find`), finding leads by every word in their name, headline, location or profile address, asked
// of the native side once the typing pauses; the filter button (F); then the page's primary
// action, Linear's "+ New issue", opening the dialog adding leads. Not while a lead's profile
// shows, whose bar is its own.
//
//   Leads                          ╭ 🔍 Find in view… ╮  (≡)  (+ Add leads)
function ListActions({
	shown,
	text,
	onText,
	filters,
	onAdd,
}: {
	shown: boolean;
	text: string;
	onText: (text: string) => void;
	filters: FilterGroup[];
	onAdd: () => void;
}) {
	if (!shown) return null;
	return (
		<BarActions>
			<Find text={text} onChange={onText} />
			<FilterMenu groups={filters} />
			<Button variant="primary" icon={<Plus aria-hidden="true" />} onClick={onAdd}>
				Add leads
			</Button>
		</BarActions>
	);
}

// How many leads the filters hide, for Linear's line under the list (@xsocial/ui's
// `HiddenByFilters`): the leads matching the search, unfiltered (`everyone`), less those listed;
// none under Archived, which no other filter narrows, nor while either count loads.
//
//   277 matching, 3 listed → "274 leads"; 4 matching, 3 listed → "1 lead"; 3 and 3 → none
function hiddenOf({
	everyone,
	leads,
	archived,
}: {
	everyone: Loaded<LeadCounts>;
	leads: Loaded<Pages<Lead>>;
	archived: boolean;
}): string | null {
	if (archived || everyone.state !== "ready" || leads.state !== "ready") return null;
	const { total } = leads.data;
	if (total === null) return null;
	const hidden = everyone.data.all - total;
	if (hidden <= 0) return null;
	return leadsText(hidden);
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
	names: TagNames;
	onOpen: (leadId: LeadId) => void;
	onMore: (cursor: string) => void;
	// Loads the list again, settling once it has: what a row's change holds out for.
	reload: () => Promise<void>;
};

// The list's state, then the list; an empty tab says what it would hold. Keyed by the search and
// tab, so a new one starts the list afresh, nothing picked.
function LeadList({ leads, query, archived, team, names, onOpen, onMore, reload }: LeadListProps) {
	if (leads.state === "loading") return <ListSkeleton />;
	if (leads.state === "failed") return <Unavailable what="the leads" />;
	if (leads.data.total === 0) return <None text={emptyText(query, archived)} />;
	return (
		<Monitored
			leads={leads.data}
			query={query}
			archived={archived}
			team={team}
			names={names}
			onOpen={onOpen}
			onMore={onMore}
			reload={reload}
		/>
	);
}

// What an empty tab says: the tier tab's text (tabs.ts, `noneText`), the tag filters', or
// Archived's.
//
// | search, tab       | text                                 |
// | ----------------- | ------------------------------------ |
// | "", archived      | "No archived leads."                 |
// | "omar", archived  | "No archived leads match “omar”."    |
// | "", all           | "No leads yet."                      |
// | "", all, tags     | "No leads match these filters."      |
function emptyText(query: LeadsQuery, archived: boolean): string {
	const tagged = query.tags !== null || query.companyTags !== null;
	if (!archived && tagged) return "No leads match these filters.";
	if (!archived) return noneText(query.search, query);
	if (query.search === "") return "No archived leads.";
	return `No archived leads match “${query.search}”.`;
}

// What the list's buttons do to leads, by id: archive them (unarchive them under Archived), and
// delete them; each picked one done with leaves the selection.
type Moves = { shelve: (ids: LeadId[]) => void; remove: (ids: LeadId[]) => void };

type MonitoredProps = {
	leads: Pages<Lead>;
	query: LeadsQuery;
	archived: boolean;
	team: Team;
	names: TagNames;
	onOpen: (leadId: LeadId) => void;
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
function Monitored({
	leads,
	query,
	archived,
	team,
	names,
	onOpen,
	onMore,
	reload,
}: MonitoredProps) {
	const [selected, setSelected] = useState<ReadonlySet<LeadId>>(new Set());
	const [changes, change] = useOptimistic<Changes, Change>(UNCHANGED, changed);
	const shown = applied(leads.items, changes);
	const picked = pickedAmong(shown, selected);

	// Hides the leads `ids` and drops them from the selection at once, as they leave the tab, then
	// does `action` to them and holds that until the list loads again.
	function leave(action: (ids: LeadId[]) => Promise<number>, ids: LeadId[]) {
		setSelected((now) => new Set([...now].filter((id) => !ids.includes(id))));
		startTransition(async () => {
			change({ kind: "gone", ids });
			await toastFailure(action(ids));
			await reload();
		});
	}

	const moves: Moves = {
		shelve: (ids) => leave(shelving(archived), ids),
		remove: (ids) => leave(api.removeLeads, ids),
	};

	// Shows the picked leads as `owner`'s at once, gives them, then holds until the list loads.
	function assign(owner: UserId) {
		const ids = picked.map((lead) => lead.id);
		startTransition(async () => {
			change({ kind: "given", ids, owner });
			await toastFailure(api.assignLeads({ ids, owner }));
			await reload();
		});
	}

	return (
		<div className="flex flex-col">
			<Header
				shown={shown}
				total={leads.total}
				detail={listDetail(query, archived, names)}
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
				tagging={{ names, companyTags: query.companyTags }}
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
function shelving(archived: boolean): (ids: LeadId[]) => Promise<number> {
	if (archived) return api.unarchiveLeads;
	return api.archiveLeads;
}

type HeaderProps = {
	shown: Lead[];
	total: number | null;
	/** What the list holds, in grey after its count (`listDetail`). */
	detail: string;
	archived: boolean;
	picked: Lead[];
	team: Team;
	onToggleAll: () => void;
	moves: Moves;
	onAssign: (owner: UserId) => void;
};

// The list's header, Linear's group header: a band of the group grey, lit at its start (a
// gradient, so it never reads as a hovered row), 36px, rounded 8px and inset
// 8px from the panel's sides, staying at the top as the list scrolls under it: a box picking
// every lead loaded so far (or none), how many leads match, and what the tab holds, in grey; once
// some are picked, how many, and the buttons that archive (unarchive, under Archived) and delete
// them together and, for an admin, the menu that gives them to a member.
//
//   ╭ ☐  1,332 leads   Every lead. In the order a run checks them.                ╮
//   ╭ ☑  3 selected                    (Assign to… ▾) (🗄 Archive 3) (🗑 Delete 3) ╮
function Header({
	shown,
	total,
	detail,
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
		<div className="sticky top-0 z-10 mx-2 flex h-9 items-center gap-3 rounded-card bg-linear-to-r from-group-glow to-group px-4">
			<input
				type="checkbox"
				aria-label="Select all leads loaded"
				checked={all}
				disabled={shown.length === 0}
				onChange={onToggleAll}
				className="size-3.5 shrink-0 accent-primary"
			/>
			<Counted total={total} picked={picked.length} detail={detail} />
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
	detail,
}: {
	total: number | null;
	picked: number;
	detail: string;
}) {
	if (picked > 0) return <span className="text-label-sm text-ink">{count(picked)} selected</span>;
	return (
		<span className="flex min-w-0 items-baseline gap-2">
			<Total total={total} />
			<span title={detail} className="truncate text-body-sm text-mute">
				{detail}
			</span>
		</span>
	);
}

/**
 * What the list open holds, as its header says it: its tab's sentence, then its tag filters'.
 *
 *   archived     → "Left out of runs and the review until unarchived. Oldest added first."
 *   tier tab all → "Every lead. In the order a run checks them."
 *   tagged       → "Every lead. Tagged “Champion”. In the order a run checks them."
 */
function listDetail(query: LeadsQuery, archived: boolean, names: TagNames): string {
	if (archived) return "Left out of runs and the review until unarchived. Oldest added first.";
	const tagged = tagsDetail(
		{ filter: query.tags, tagById: names.lead },
		{ filter: query.companyTags, tagById: names.company },
	);
	return [tabDetail(query), tagged, "In the order a run checks them."]
		.filter((sentence) => sentence !== "")
		.join(" ");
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
	tagging: RowTagging;
	reload: () => Promise<void>;
	onOpen: (id: LeadId) => void;
	onToggle: (id: LeadId) => void;
	moves: Moves;
};

/** What a row's tags need: the org's tags by id, and the company-tag filter it matched. */
type RowTagging = { names: TagNames; companyTags: TagFilter | null };

// The leads loaded, Linear's rows: no rule between them, inset 8px from the panel's sides as the
// group header is; `none` once the last of them left the tab.
function Rows({
	shown,
	none,
	archived,
	selected,
	members,
	admin,
	tagging,
	reload,
	onOpen,
	onToggle,
	moves,
}: RowsProps) {
	if (shown.length === 0) return <None text={none} />;
	return (
		<ul className="flex flex-col px-2">
			{shown.map((lead) => (
				<LeadRow
					key={lead.id}
					lead={lead}
					archived={archived}
					picked={selected.has(lead.id)}
					picking={selected.size > 0}
					members={members}
					admin={admin}
					tagging={tagging}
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
	tagging: RowTagging;
	// Loads the list again: what giving the lead to another holds its new owner's disc out for.
	reload: () => Promise<void>;
	onOpen: () => void;
	onToggle: () => void;
	onShelve: () => void;
	onRemove: () => void;
};

// A lead, as one dense line, washed half the hover grey under the pointer (quieter than the group
// header) and tinted with the accent once picked: a box to pick them (on hover, or once any is
// picked), their picture and name, then what they do in grey, which open their profile page;
// their tags, and while a company-tag filter includes some, those of its companies it matched,
// marked with a building; on hover, their LinkedIn profile, their notes (what the user taught
// Claude about engaging with them, notes.tsx), archiving them (unarchiving, under Archived) and
// deleting them alone; who owns them (owner.tsx); and the day they were added. Deleting keeps
// their history, so adding them back later does not show old activity as new.
function LeadRow({
	lead,
	archived,
	picked,
	picking,
	members,
	admin,
	tagging,
	reload,
	onOpen,
	onToggle,
	onShelve,
	onRemove,
}: LeadRowProps) {
	const [notes, setNotes] = useState(false);
	const name = leadLabel(lead);

	return (
		<li className={`group rounded-card ${picked ? "bg-accent/10" : ""}`}>
			<div className="flex h-11 items-center gap-3 rounded-card px-4 hover:bg-hairline-soft/50">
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
				<Tags ids={lead.tagIds} tagById={tagging.names.lead} />
				<Tags
					ids={matchedCompanyTags(lead, tagging.companyTags)}
					tagById={tagging.names.company}
					icon={<Building2 />}
				/>
				<div className="flex shrink-0 items-center opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
					<IconButton
						label={`${name} on LinkedIn`}
						size="sm"
						icon={<ExternalLink aria-hidden="true" className="size-4" />}
						onClick={() => toastFailure(api.openLinkedin(lead.linkedinUrl))}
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
		<div className="px-4 pb-3 ps-11">
			<div className="max-w-xl rounded-sm bg-hairline-soft px-3 py-2.5">
				<LeadNotes lead={lead} />
			</div>
		</div>
	);
}

// A few rows' shape while they load.
function ListSkeleton() {
	return (
		<div className="flex flex-col">
			<span className="sr-only">Loading leads</span>
			<RowSkeleton />
			<RowSkeleton />
			<RowSkeleton />
		</div>
	);
}

// One row's shape, inset as a row is (8px, then its own 16px).
function RowSkeleton() {
	return (
		<div className="mx-2 flex h-11 items-center gap-3 px-4">
			<Skeleton className="size-6 rounded-full" />
			<Skeleton className="h-4 w-40" />
			<Skeleton className="h-4 w-1/3" />
			<Skeleton className="ms-auto h-4 w-12" />
		</div>
	);
}
