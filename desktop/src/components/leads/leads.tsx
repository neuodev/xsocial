import {
	type LeadId,
	LeadIdSchema,
	type Mark,
	type Stage,
	StageSchema,
	type SubjectTag,
	type SubjectTagId,
	SubjectTagIdSchema,
	type UserId,
	UserIdSchema,
} from "@xsocial/common";
import {
	type AnyOf,
	Avatar,
	Button,
	FilterBar,
	type FilterGroup,
	FilterMenu,
	Find,
	HiddenByFilters,
	IconButton,
	More,
	Skeleton,
	StageMark,
	TagPills,
} from "@xsocial/ui";
import { cva } from "class-variance-authority";
import {
	Archive,
	ArchiveRestore,
	BadgeCheck,
	Building2,
	ChartNoAxesColumnIncreasing,
	CircleUserRound,
	ExternalLink,
	Flame,
	Gauge,
	MessageSquareCheck,
	NotebookPen,
	Plus,
	Tag,
	Trash2,
} from "lucide-react";
import { type ReactNode, startTransition, useEffect, useOptimistic, useRef, useState } from "react";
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
	toastFailure,
} from "@/api";
import type { Topic } from "@/changes";
import { Unavailable } from "@/components/common/unavailable";
import { BarActions } from "@/components/frame";
import { AddLeads } from "@/components/leads/add";
import {
	ARCHIVED,
	bandChoices,
	filtersDetail,
	type LeadFilters,
	LeadFiltersSchema,
	NO_FILTERS,
	noneText,
	stageChoices,
	statusOf,
	tierChoices,
} from "@/components/leads/criteria";
import {
	addChange,
	applyChanges,
	type Change,
	type Changes,
	findPicked,
	toggleAll,
	toggleLead,
	UNCHANGED,
} from "@/components/leads/filter";
import { LeadNotes } from "@/components/leads/notes";
import { AssignTo, Owner } from "@/components/leads/owner";
import { LeadProfile } from "@/components/profile/profile";
import { tagNames } from "@/components/tagging/names";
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
 * owners and tags ("leads"); their companies, whose tags the company tag filter keeps them by
 * ("companies"); and the order a run checks them in, which their tiers and bands follow: the
 * tags' ranks ("tags"), when each was last checked and what it posted ("runs"), and how
 * important its posts were judged, as their proposals were written or by hand ("proposals",
 * "activities"). What is scheduled or done on their posts shows nowhere on the list.
 */
const LEAD_LIST_TOPICS: readonly Topic[] = [
	"leads",
	"companies",
	"tags",
	"runs",
	"proposals",
	"activities",
];

// Leads, the module's own page, as a Linear list view: in the bar, the find (on ⌘F), the filter
// button (F), holding the status (tiers, or Archived), the bands of importance, the assignees,
// the lead tags and the company tags, several of each ticked at once (`leadFilters`), and Add
// leads; under it, while any filter is applied, Linear's filter bar (@xsocial/ui's `FilterBar`);
// then one dense row per lead under a group header saying how many the filters keep and what
// they are, which picks them all, and under them how many the filters hide (`hiddenOf`). The
// list shows the leads in the order a run checks them, a page at a time as it scrolls, paged by
// cursor (hooks/pages.ts), and loaded again, with the filters' counts, whenever the app says
// something changed. Add leads opens a dialog to paste LinkedIn profiles into (add.tsx).
//
//   Leads                             ╭ 🔍 Find in view… ╮ (≡) (+ Add leads)   ← the find on ⌘F
//   ──────────────────────────────────────────────────────────────────────────────────────
//   ╭ [◔ Status │ is any of │ Active, Quiet │ ✕] [# Lead tag │ is │ Champion │ ✕] +  Clear ╮
//   ╭ ☐  12 leads   Matching the filters. In the order a run checks them.              ╮
//      (AS) Ahmed Salah   Senior Technical Recruiter · Giza                  (M)   Oct 11
//                     1,320 leads hidden by filters   Clear Filters ✕
//
// A row opens the lead's profile (profile/profile.tsx) in the screen's place; its box, shown on
// hover or once any is picked, picks it, to remove several at once, or for an admin to give to a
// member. The list stays mounted beneath a profile, only hidden, so Back finds it as it was
// left: the same search, filters, pages loaded and selection, scrolled back to where it was. The
// filters but Archived are remembered, so the app reopens on them (hooks/remembered.ts); a
// profile is not: Leads, from the sidebar or as the app reopens, always opens on the list.
//
// `org` is null while the server is out of reach and the org unknown: no owners show then.
export function Leads({ org }: { org: Org | null }) {
	const [members] = useCommand(() => membersOf(org), org === null ? "" : org.id, {
		topics: ["members"],
	});
	const team: Team = { org, members };
	const [findText, setFindText] = useState("");
	const [filters, setFilters] = useRemembered("lead-filters", LeadFiltersSchema, NO_FILTERS);
	// Whether Archived is ticked, listing the archived leads in place of the filters'; not
	// remembered, as a profile is not: Leads always reopens on the list.
	const [archived, setArchived] = useState(false);
	const [opened, setOpened] = useState<LeadId | null>(null);
	// Whether the dialog adding leads is open, opened by Add leads in the bar (add.tsx).
	const [adding, setAdding] = useState(false);
	const returnTo = useRef(0);
	const search = useSettled(findText.trim(), SETTLE_MS);
	const query: LeadsQuery = { search, ...filters };
	const listKey = JSON.stringify({ ...query, archived });
	const [leads, loadMore, reload] = usePages(
		async (cursor) => {
			const leadPage = await pageOf({ query, archived, cursor });
			return { items: leadPage.leads, next: leadPage.next, total: leadPage.total };
		},
		listKey,
		{ id: (lead) => lead.id, topics: LEAD_LIST_TOPICS },
	);
	// The status and importance counts: under the search and the other filters, their own left
	// aside (the native side ignores them), so ticking a tier asks for none again.
	const countedQuery: LeadsQuery = { ...query, tiers: [], importance: [] };
	const [counts] = useCommand(() => api.countLeads(countedQuery), JSON.stringify(countedQuery), {
		topics: LEAD_LIST_TOPICS,
	});
	const [archivedCount] = useCommand(() => archivedTotal(search), search, {
		topics: ["leads"],
	});
	// The leads matching the search, no filter applied: what the filters hide is counted from it.
	const [everyoneCounts] = useCommand(() => api.countLeads({ search, ...NO_FILTERS }), search, {
		topics: LEAD_LIST_TOPICS,
	});
	// The org's lead tags and company tags, the tag filters' choices.
	const [leadTags] = useCommand(() => api.subjectTags("lead"), "lead-tags", { topics: ["tags"] });
	const [companyTags] = useCommand(() => api.subjectTags("company"), "company-tags", {
		topics: ["tags"],
	});
	const { scroller } = useFrame();

	// A profile opens at its top; the list comes back where it was left. The screen scrolls in
	// its panel, not the window (frame.tsx).
	useEffect(() => {
		scroller?.scrollTo(0, opened === null ? returnTo.current : 0);
	}, [opened, scroller]);

	// Opens the lead's profile, remembering where the list was scrolled to.
	function openLead(leadId: LeadId) {
		if (scroller !== null) returnTo.current = scroller.scrollTop;
		setOpened(leadId);
	}

	// A lead asked for from elsewhere (found in the spotlight) opens its profile (showing.ts); its
	// id comes on a window event as a plain string, so branded here.
	useShowing("leads", (id) => openLead(LeadIdSchema.parse(id)));

	// The filter menu's groups: the status (tiers, or Archived), the bands, the stages, the
	// assignees and the two sets of tags.
	const filterGroups = buildLeadFilters({
		counts: countsOf(counts),
		stored: storedCount(archivedCount),
		filters,
		archived,
		onFilters: setFilters,
		onArchived: setArchived,
		members,
		tags: { lead: leadTags, company: companyTags },
	});

	return (
		<>
			<div hidden={opened !== null} className="flex flex-col pt-2">
				<ListActions
					shown={opened === null}
					text={findText}
					onText={setFindText}
					groups={filterGroups}
					onAdd={() => setAdding(true)}
				/>
				<FilterBar groups={filterGroups} />
				<AddLeads open={adding} onClose={() => setAdding(false)} />
				<LeadList
					key={listKey}
					leads={leads}
					query={query}
					archived={archived}
					team={team}
					tags={leadTags}
					onOpen={openLead}
					onMore={loadMore}
					reload={reload}
				/>
				<HiddenByFilters
					hidden={hiddenOf({ everyone: everyoneCounts, leads, archived })}
					groups={filterGroups}
				/>
			</div>
			<Opened leadId={opened} onBack={() => setOpened(null)} />
		</>
	);
}

// A page of the leads the screen lists, from the lead `cursor` on: those on the list matching
// the search and filters, in the order a run checks them; or, under Archived, the archived ones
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

/** The org's lead tags and company tags, as they load: the tag filters' choices. */
type TagSets = { lead: Loaded<SubjectTag[]>; company: Loaded<SubjectTag[]> };

/** The filters as they stand, and what changing them does. */
type Filtering = {
	filters: LeadFilters;
	onFilters: (filters: LeadFilters) => void;
};

/**
 * Builds the list's filters, Linear's (@xsocial/ui's `FilterMenu`, and its bar `FilterBar`), each
 * ticking several choices, a lead kept when it has any of them: the status (`statusGroup`), the
 * band of importance (`bandGroup`), the stage (`buildStageGroup`), the assignee (`assigneeGroup`)
 * and the lead and company tags (`tagGroup`), these last three once their choices load. Archived
 * lists every archived lead, of every member, as the API keeps them: no other filter shows under
 * it.
 *
 *   on the list → Status, Importance, Stage, Assignee, Lead tag, Company tag
 *   Archived    → Status
 */
function buildLeadFilters({
	counts,
	stored,
	filters,
	archived,
	onFilters,
	onArchived,
	members,
	tags,
}: Filtering & {
	counts: LeadCounts | null;
	stored: number | null;
	archived: boolean;
	onArchived: (archived: boolean) => void;
	members: Loaded<Member[]>;
	tags: TagSets;
}): FilterGroup[] {
	const statusFilter = statusGroup({ counts, stored, filters, archived, onFilters, onArchived });
	if (archived) return [statusFilter];
	// Sets one of the filters, the others as they stand.
	const setFilter = (changedFilter: Partial<LeadFilters>) =>
		onFilters({ ...filters, ...changedFilter });
	return [
		statusFilter,
		bandGroup({ counts, filters, onFilters }),
		buildStageGroup({ filters, onFilters }),
		assigneeGroup({
			owners: filters.owners,
			members,
			onOwners: (owners) => setFilter({ owners }),
		}),
		tagGroup({
			label: "Lead tag",
			icon: <Tag />,
			tags: tags.lead,
			ticked: filters.leadTags,
			onTick: (leadTags) => setFilter({ leadTags }),
		}),
		tagGroup({
			label: "Company tag",
			icon: <Building2 />,
			tags: tags.company,
			ticked: filters.companyTags,
			onTick: (companyTags) => setFilter({ companyTags }),
		}),
	].filter((group) => group !== null);
}

/**
 * The status filter, with its counts: the tiers (criteria.ts, `tierChoices`) in the order a run
 * checks them, or Archived (the leads put aside, left out of runs), with how many archived leads
 * match the search (`stored`). Archived never stands with a tier: ticking either unticks the
 * other (criteria.ts, `statusOf`).
 *
 *   Status: Fresh 1,165, Active 167 ✓, Quiet 5 ✓, Dormant 0, Archived 4
 */
function statusGroup({
	counts,
	stored,
	filters,
	archived,
	onFilters,
	onArchived,
}: Filtering & {
	counts: LeadCounts | null;
	stored: number | null;
	archived: boolean;
	onArchived: (archived: boolean) => void;
}): AnyOf {
	return {
		label: "Status",
		icon: <Gauge />,
		multiple: true,
		values: statusValues(filters, archived),
		options: [...tierChoices(counts), { value: ARCHIVED, label: "Archived", count: stored }],
		onChange: (ticked) => {
			const status = statusOf(ticked, archived);
			onArchived(status.archived);
			onFilters({ ...filters, tiers: status.tiers });
		},
	};
}

/** The statuses ticked: Archived alone while it is, else the tiers. */
function statusValues(filters: LeadFilters, archived: boolean): string[] {
	if (archived) return [ARCHIVED];
	return filters.tiers;
}

/**
 * The band of importance filter, each band counted within the tiers ticked, or every tier when
 * none is (criteria.ts, `bandChoices`).
 *
 *   Active ✓ → Importance: High 10, Medium 49 ✓, Other 108
 */
function bandGroup({
	counts,
	filters,
	onFilters,
}: Filtering & { counts: LeadCounts | null }): AnyOf {
	return {
		label: "Importance",
		icon: <ChartNoAxesColumnIncreasing />,
		multiple: true,
		values: filters.importance,
		options: bandChoices(counts, filters.tiers),
		onChange: (ticked) => onFilters({ ...filters, importance: ticked.flatMap(bandOf) }),
	};
}

/**
 * Builds the stage filter (docs/warm.md): the stages, Warm first, as the one a member acts on,
 * the leads in any of those ticked listed; uncounted, and none never decided.
 *
 *   Stage: Warm ✓, New, Warming, Invited, Connected ✓, Messaged, Converted, Cold, Abandoned
 */
function buildStageGroup({ filters, onFilters }: Filtering): AnyOf {
	return {
		label: "Stage",
		icon: <Flame />,
		multiple: true,
		values: filters.stages,
		options: stageChoices(),
		onChange: (ticked) => onFilters({ ...filters, stages: ticked.flatMap(parseStage) }),
	};
}

/** Parses the stage a filter's value names, as a list of it: "warm" → ["warm"]; none else. */
function parseStage(value: string): Stage[] {
	const parsedStage = StageSchema.safeParse(value);
	if (!parsedStage.success) return [];
	return [parsedStage.data];
}

/** The band a filter's value names, as a list of it: "high" → ["high"]; none for another. */
function bandOf(value: string): Band[] {
	const parsed = z.enum(BANDS).safeParse(value);
	if (!parsed.success) return [];
	return [parsed.data];
}

/**
 * The assignee filter, Linear's: the members, by their names (as their discs name them,
 * owner.tsx), the leads any of those ticked own listed (and counted in the status filter); none
 * until the members load.
 *
 *   Assignee: Jane Doe ✓, Omar Kamal ✓
 */
function assigneeGroup({
	owners,
	members,
	onOwners,
}: {
	owners: UserId[];
	members: Loaded<Member[]>;
	onOwners: (owners: UserId[]) => void;
}): AnyOf | null {
	if (members.state !== "ready") return null;
	return {
		label: "Assignee",
		icon: <CircleUserRound />,
		multiple: true,
		values: owners,
		options: members.data.map((member) => ({
			value: member.userId,
			label: member.name,
			count: null,
		})),
		onChange: (ticked) => onOwners(ticked.map((id) => UserIdSchema.parse(id))),
	};
}

/**
 * A tag filter, the lead tags' or the company tags': the org's tags of that set by name, the
 * leads having any of those ticked listed (on themselves, or on a company they work at); none
 * until the tags load, or while the org has none.
 *
 *   Lead tag: Champion ✓, Buyer, Decision maker ✓
 */
function tagGroup({
	label,
	icon,
	tags,
	ticked,
	onTick,
}: {
	label: string;
	icon: ReactNode;
	tags: Loaded<SubjectTag[]>;
	ticked: SubjectTagId[];
	onTick: (ticked: SubjectTagId[]) => void;
}): AnyOf | null {
	if (tags.state !== "ready" || tags.data.length === 0) return null;
	return {
		label,
		icon,
		multiple: true,
		values: ticked,
		options: tags.data.map((tag) => ({ value: tag.id, label: tag.name, count: null })),
		onChange: (values) => onTick(values.map((id) => SubjectTagIdSchema.parse(id))),
	};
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
	groups,
	onAdd,
}: {
	shown: boolean;
	text: string;
	onText: (text: string) => void;
	groups: FilterGroup[];
	onAdd: () => void;
}) {
	if (!shown) return null;
	return (
		<BarActions>
			<Find text={text} onChange={onText} />
			<FilterMenu groups={groups} />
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
	// Whether Archived is ticked: the archived leads, the search alone narrowing them.
	archived: boolean;
	team: Team;
	// The org's lead tags, as they load, to name each row's own.
	tags: Loaded<SubjectTag[]>;
	onOpen: (leadId: LeadId) => void;
	onMore: (cursor: string) => void;
	// Loads the list again, settling once it has: what a row's change holds out for.
	reload: () => Promise<void>;
};

// The list's state, then the list; an empty list says what it would hold. Keyed by the search
// and filters, so new ones start the list afresh, nothing picked.
function LeadList({ leads, query, archived, team, tags, onOpen, onMore, reload }: LeadListProps) {
	if (leads.state === "loading") return <ListSkeleton />;
	if (leads.state === "failed") return <Unavailable what="the leads" />;
	if (leads.data.total === 0) return <None text={emptyText(query, archived)} />;
	return (
		<Monitored
			leads={leads.data}
			query={query}
			archived={archived}
			team={team}
			tags={tags}
			onOpen={onOpen}
			onMore={onMore}
			reload={reload}
		/>
	);
}

// What an empty list says: the filters' text (criteria.ts, `noneText`), or Archived's.
//
// | search, filters   | text                                 |
// | ----------------- | ------------------------------------ |
// | "", archived      | "No archived leads."                 |
// | "omar", archived  | "No archived leads match “omar”."    |
// | "", none          | "No leads yet."                      |
function emptyText(query: LeadsQuery, archived: boolean): string {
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
	tags: Loaded<SubjectTag[]>;
	onOpen: (leadId: LeadId) => void;
	onMore: (cursor: string) => void;
	reload: () => Promise<void>;
};

// The leads matching the search and filters, loaded so far, under their header, with a selection to
// archive (or, under Archived, unarchive) or delete several at once, or for an admin to give to
// a member, and the next page's skeleton at the end, which asks for it as it scrolls near (More).
//
// The selection holds ids; the header counts, archives, deletes, assigns and marks only the
// picked leads loaded (filter.ts), so a lead never changes out of sight. Every move is
// optimistic: the leads archived, unarchived or deleted leave the list and the selection at once,
// those assigned show their new owner at once, those marked the stage the mark moves them to,
// each held until the list loads again (`reload`), which puts back what the server refused. The
// leads assigned or marked stay picked.
function Monitored({ leads, query, archived, team, tags, onOpen, onMore, reload }: MonitoredProps) {
	const [selected, setSelected] = useState<ReadonlySet<LeadId>>(new Set());
	const [changes, showChange] = useOptimistic<Changes, Change>(UNCHANGED, addChange);
	const shownLeads = applyChanges(leads.items, changes);
	const pickedLeads = findPicked(shownLeads, selected);

	// Hides the leads `ids` and drops them from the selection at once, as they leave the tab, then
	// does `action` to them and holds that until the list loads again.
	function removeFromList(action: (ids: LeadId[]) => Promise<number>, ids: LeadId[]) {
		setSelected((selectedNow) => new Set([...selectedNow].filter((id) => !ids.includes(id))));
		startTransition(async () => {
			showChange({ kind: "gone", ids });
			await toastFailure(action(ids));
			await reload();
		});
	}

	const moves: Moves = {
		shelve: (ids) => removeFromList(shelving(archived), ids),
		remove: (ids) => removeFromList(api.removeLeads, ids),
	};

	// Shows the picked leads as `owner`'s at once, gives them, then holds until the list loads.
	function assignPicked(owner: UserId) {
		const pickedIds = pickedLeads.map((lead) => lead.id);
		startTransition(async () => {
			showChange({ kind: "given", ids: pickedIds, owner });
			await toastFailure(api.assignLeads({ ids: pickedIds, owner }));
			await reload();
		});
	}

	// Shows the picked leads in the stage `mark` moves them to at once, marks them, then holds
	// until the list loads.
	function markPicked(mark: Mark) {
		const pickedIds = pickedLeads.map((lead) => lead.id);
		startTransition(async () => {
			showChange({ kind: "marked", ids: pickedIds, mark });
			await toastFailure(api.setLeadMarks(pickedIds, mark));
			await reload();
		});
	}

	return (
		<div className="flex flex-col">
			<Header
				shown={shownLeads}
				total={leads.total}
				query={query}
				archived={archived}
				picked={pickedLeads}
				team={team}
				onToggleAll={() => setSelected(toggleAll(shownLeads, selected))}
				moves={moves}
				onAssign={assignPicked}
				onMark={markPicked}
			/>
			<Rows
				shown={shownLeads}
				none={emptyText(query, archived)}
				archived={archived}
				selected={selected}
				members={team.members}
				admin={team.org?.role === "admin"}
				tags={tags}
				reload={reload}
				onOpen={onOpen}
				onToggle={(id) => setSelected(toggleLead(selected, id))}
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
	query: LeadsQuery;
	archived: boolean;
	picked: Lead[];
	team: Team;
	onToggleAll: () => void;
	moves: Moves;
	onAssign: (owner: UserId) => void;
	// Marks the picked leads messaged or converted (docs/warm.md).
	onMark: (mark: Mark) => void;
};

// The list's header, Linear's group header: a band of the group grey, lit at its start (a
// gradient, so it never reads as a hovered row), 36px, rounded 8px and inset
// 8px from the panel's sides, staying at the top as the list scrolls under it: a box picking
// every lead loaded so far (or none), how many leads match, and what the tab holds, in grey; once
// some are picked, how many, the icon buttons that mark them messaged or converted (docs/warm.md:
// only the member can say so), the buttons that archive (unarchive, under Archived) and delete
// them together and, for an admin, the menu that gives them to a member.
//
//   ╭ ☐  1,332 leads   Every lead. In the order a run checks them.                       ╮
//   ╭ ☑  3 selected        (✉✓) (✪) (Assign to… ▾) (🗄 Archive 3) (🗑 Delete 3)            ╮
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
	onMark,
}: HeaderProps) {
	const pickedIds = picked.map((lead) => lead.id);
	const isAllPicked = shown.length > 0 && picked.length === shown.length;
	return (
		<div className="sticky top-0 z-10 mx-2 flex h-9 items-center gap-3 rounded-card bg-linear-to-r from-group-glow to-group px-4">
			<input
				type="checkbox"
				aria-label="Select all leads loaded"
				checked={isAllPicked}
				disabled={shown.length === 0}
				onChange={onToggleAll}
				className="size-3.5 shrink-0 accent-primary"
			/>
			<Counted total={total} picked={picked.length} query={query} archived={archived} />
			<div className="ms-auto flex items-center gap-2">
				<MarkPicked picked={picked.length} archived={archived} onMark={onMark} />
				<AssignTo
					org={team.org}
					members={team.members}
					picked={picked.length}
					onAssign={onAssign}
				/>
				<ShelvePicked
					picked={picked.length}
					archived={archived}
					onShelve={() => moves.shelve(pickedIds)}
				/>
				<RemovePicked picked={picked.length} onRemove={() => moves.remove(pickedIds)} />
			</div>
		</div>
	);
}

// Marks the picked leads together, Linear's icon buttons in the selection's bar: "I sent them
// the first message" (counted once connected) and "Converted" (customers); nothing while none is
// picked, or under Archived, where a lead is abandoned whatever its marks.
function MarkPicked({
	picked,
	archived,
	onMark,
}: {
	picked: number;
	archived: boolean;
	onMark: (mark: Mark) => void;
}) {
	if (picked === 0 || archived) return null;
	return (
		<span className="flex items-center gap-1">
			<IconButton
				label={`I sent ${count(picked)} the first message`}
				size="sm"
				icon={<MessageSquareCheck aria-hidden="true" className="size-4" />}
				onClick={() => onMark("messaged")}
			/>
			<IconButton
				label={`Mark ${count(picked)} converted`}
				size="sm"
				icon={<BadgeCheck aria-hidden="true" className="size-4" />}
				onClick={() => onMark("converted")}
			/>
		</span>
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

// What the list holds, as its header says it (criteria.ts, `filtersDetail`).
//
//   archived    → "Left out of runs and the review until unarchived. Oldest added first."
//   no filter   → "Every lead. In the order a run checks them."
//   a lead tag  → "Matching the filters. In the order a run checks them."
function listDetail(query: LeadsQuery, archived: boolean): string {
	if (archived) return "Left out of runs and the review until unarchived. Oldest added first.";
	return `${filtersDetail(query)} In the order a run checks them.`;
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
	// The org's lead tags, as they load, to name each row's own.
	tags: Loaded<SubjectTag[]>;
	reload: () => Promise<void>;
	onOpen: (id: LeadId) => void;
	onToggle: (id: LeadId) => void;
	moves: Moves;
};

// The leads loaded, Linear's rows: no rule between them, inset 8px from the panel's sides as the
// group header is; `none` once the last of them left the list.
function Rows({
	shown,
	none,
	archived,
	selected,
	members,
	admin,
	tags,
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
					tags={tagNames(lead.tagIds, tags)}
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
	// The names of its lead tags, in the order the org added them: "Champion", "Buyer".
	tags: string[];
	// Loads the list again: what giving the lead to another holds its new owner's disc out for.
	reload: () => Promise<void>;
	onOpen: () => void;
	onToggle: () => void;
	onShelve: () => void;
	onRemove: () => void;
};

// A lead's row, tinted with the accent once picked.
const leadRow = cva("group rounded-card", {
	variants: { picked: { true: "bg-accent/10", false: "" } },
});

// A row's box: shown once any lead is picked; otherwise only while the row is hovered.
const rowBox = cva(
	"size-3.5 shrink-0 accent-primary transition-opacity focus-visible:opacity-100 group-hover:opacity-100",
	{ variants: { shown: { true: "opacity-100", false: "opacity-0" } } },
);

// A lead, as one dense line, washed half the hover grey under the pointer (quieter than the group
// header) and tinted with the accent once picked: a box to pick them (on hover, or once any is
// picked); their stage's icon, as Linear puts an issue's status before its title (docs/warm.md,
// @xsocial/ui's `StageMark`: named in its tooltip, an empty slot until first decided); their
// picture and name, then what they do in grey, which open their profile page; their lead tags,
// as the Companies list shows a company's (@xsocial/ui's `TagPills`: the first two, then how
// many more); on hover, their LinkedIn profile, their notes (what the user taught Claude about
// engaging with them, notes.tsx), archiving them (unarchiving, under Archived) and deleting them
// alone; who owns them (owner.tsx); and the day they were added. Deleting keeps their history,
// so adding them back later does not show old activity as new.
//
//   ☐ ◑ (AS) Ahmed Salah  Senior Recruiter · Giza        (• Champion) (• Buyer) +1  (M)  Oct 11
function LeadRow({
	lead,
	archived,
	picked,
	picking,
	members,
	admin,
	tags,
	reload,
	onOpen,
	onToggle,
	onShelve,
	onRemove,
}: LeadRowProps) {
	const [isNotesOpen, setNotesOpen] = useState(false);
	const leadName = leadLabel(lead);

	return (
		<li className={leadRow({ picked })}>
			<div className="flex h-11 items-center gap-3 rounded-card px-4 hover:bg-hairline-soft/50">
				<input
					type="checkbox"
					aria-label={`Select ${leadName}`}
					checked={picked}
					onChange={onToggle}
					className={rowBox({ shown: picked || picking })}
				/>
				<button
					type="button"
					onClick={onOpen}
					className="flex min-w-0 flex-1 cursor-pointer items-center gap-2.5 text-start"
				>
					<StageMark stage={lead.stage} />
					<Avatar label={leadName} url={lead.pictureUrl} size="sm" />
					<span dir="auto" className="max-w-[45%] shrink-0 truncate text-body-md text-ink">
						<bdi>{leadName}</bdi>
					</span>
					<About lead={lead} />
				</button>
				<TagPills names={tags} />
				<div className="flex shrink-0 items-center opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
					<IconButton
						label={`${leadName} on LinkedIn`}
						size="sm"
						icon={<ExternalLink aria-hidden="true" className="size-4" />}
						onClick={() => toastFailure(api.openLinkedin(lead.linkedinUrl))}
					/>
					<IconButton
						label={`Notes about ${leadName}`}
						size="sm"
						icon={<NotebookPen aria-hidden="true" className="size-4" />}
						aria-expanded={isNotesOpen}
						onClick={() => setNotesOpen(!isNotesOpen)}
					/>
					<IconButton
						label={`${shelveLabel(archived)} ${leadName}`}
						size="sm"
						icon={<ShelveIcon archived={archived} />}
						onClick={onShelve}
					/>
					<IconButton
						label={`Delete ${leadName}`}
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
			<Notes open={isNotesOpen} lead={lead} />
		</li>
	);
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
