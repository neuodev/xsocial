import {
	type Company,
	type CompanyId,
	companyName,
	type SubjectTag,
	type SubjectTagId,
	type UserId,
} from "@xsocial/common";
import {
	Avatar,
	Button,
	EmptyState,
	FilterBar,
	type FilterGroup,
	FilterMenu,
	Find,
	More,
	Skeleton,
} from "@xsocial/ui";
import { CircleUserRound, Plus, UserRound, UsersRound } from "lucide-react";
import { useState } from "react";
import { isDefined } from "remeda";
import { z } from "zod";

import { type AccountStanding, api, toastFailure } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { BuildingArt } from "@/components/companies/art";
import { ANYONE, aboutOf, filterOf, MINE, NO_ONE, noneText } from "@/components/companies/facts";
import { FollowCompany } from "@/components/companies/follow";
import { CompanyPage } from "@/components/companies/page";
import { BarActions } from "@/components/frame";
import { nameOf, ordered, type Team } from "@/components/issues/people";
import { AssigneePicker } from "@/components/issues/pickers";
import { loadedTeam, useTeam } from "@/components/issues/team";
import { date, plural, shortDate } from "@/format";
import { useCommand } from "@/hooks/command";
import { useHeld } from "@/hooks/optimistic/held";
import { usePages } from "@/hooks/pages";
import { useRemembered } from "@/hooks/remembered";
import { useSettled } from "@/hooks/settled";

/** How long typing must pause before the search is asked of the native side, in milliseconds. */
const SETTLE_MS = 300;

/**
 * Leads › Companies, Linear's list: the companies the org follows, the latest followed first, a
 * page at a time as it scrolls (hooks/pages.ts), each row opening the company's page in the
 * list's place (page.tsx), "Companies" in the path going back. In the bar, the find (⌘F), the
 * filter button (F) holding the assignee, and "+ Follow company", the page's one primary action,
 * opening its dialog (follow.tsx).
 *
 *   Leads › Companies                  ╭ 🔍 Find in view… ╮  (≡)  (+ Follow company)
 *   [N] Neuodev  Hiring, done well          (• Customer)  👥 11-50  👤 3  (j)  Nov 12
 *   [A] acme     Looking up…                                               (o)  Nov 14
 *
 * The assignee picked is remembered, so the screen reopens on it (hooks/remembered.ts); a
 * company's page is not.
 */
export function Companies({ account }: { account: AccountStanding }) {
	const team = loadedTeam(useTeam(account));
	const [text, setText] = useState("");
	const [assignee, setAssignee] = useRemembered("companies-assignee", z.string(), ANYONE);
	const [opened, setOpened] = useState<CompanyId | null>(null);
	const [following, setFollowing] = useState(false);
	const search = useSettled(text.trim(), SETTLE_MS);
	const filters = companyFilters({ team, assignee, onAssignee: setAssignee });

	if (opened !== null) {
		return <CompanyPage key={opened} id={opened} team={team} onBack={() => setOpened(null)} />;
	}
	return (
		<div className="flex flex-col pt-2">
			<BarActions>
				<Find text={text} onChange={setText} />
				<FilterMenu groups={filters} />
				<Button
					variant="primary"
					icon={<Plus aria-hidden="true" />}
					onClick={() => setFollowing(true)}
				>
					Follow company
				</Button>
			</BarActions>
			<FilterBar groups={filters} />
			<CompanyList
				search={search}
				assignee={assignee}
				team={team}
				onOpen={setOpened}
				onFollow={() => setFollowing(true)}
			/>
			<FollowCompany
				open={following}
				onClose={() => setFollowing(false)}
				onFollowed={(id) => {
					setFollowing(false);
					setOpened(id);
				}}
			/>
		</div>
	);
}

/**
 * The list's one filter, Linear's (@xsocial/ui's `FilterMenu`, and its bar `FilterBar`): whose
 * companies, the user's own first, then those of no one, then each member's, the user first.
 *
 *   Assignee: Any assignee, Assigned to me ✓, No assignee, Jane Doe, Omar Kamal
 */
function companyFilters({
	team,
	assignee,
	onAssignee,
}: {
	/** The org's members and who is asking; null until loaded, when only the first three show. */
	team: Team | null;
	/** The filter's value: "anyone", "me", "none" or a member's user id. */
	assignee: string;
	/** Picks another. */
	onAssignee: (assignee: string) => void;
}): FilterGroup[] {
	const members = team === null ? [] : ordered(team.members, team.me);
	return [
		{
			label: "Assignee",
			icon: <CircleUserRound />,
			all: ANYONE,
			value: assignee,
			options: [
				{ value: ANYONE, label: "Any assignee", count: null },
				{ value: MINE, label: "Assigned to me", count: null },
				{ value: NO_ONE, label: "No assignee", count: null },
				...members.map((member) => ({
					value: member.userId,
					label: nameOf(member),
					count: null,
				})),
			],
			onChange: onAssignee,
		},
	];
}

/** The most tags a row shows before "+2". */
const SHOWN_TAGS = 2;

/**
 * The companies matching the search and filter, a page at a time, as Linear lists issues; why
 * none, when none do. The company tags are read once, to name each row's.
 */
function CompanyList({
	search,
	assignee,
	team,
	onOpen,
	onFollow,
}: {
	/** The words searched, once typing paused. */
	search: string;
	/** The assignee filter's value. */
	assignee: string;
	/** The org's members and who is asking; null until loaded. */
	team: Team | null;
	/** Opens a company's page. */
	onOpen: (id: CompanyId) => void;
	/** Opens the dialog following a company. */
	onFollow: () => void;
}) {
	const filter = filterOf(search, assignee);
	const [companies, more] = usePages(
		(from) => api.companies(filter, from),
		JSON.stringify(filter),
		{ id: (company) => company.id, topics: ["companies"] },
	);
	const [tags] = useCommand(() => api.subjectTags("company"), "company-tags", {
		topics: ["tags"],
	});
	const tagById = new Map(
		tags.state === "ready" ? tags.data.map((tag) => [tag.id, tag] as const) : [],
	);
	if (companies.state === "loading") return <ListSkeleton />;
	if (companies.state === "failed") return <Unavailable what="the companies" />;
	if (companies.data.items.length === 0) {
		return <NoCompanies none={noneText(search, assignee)} onFollow={onFollow} />;
	}
	return (
		<div className="flex flex-col px-2 pb-6">
			<ul className="flex flex-col gap-px">
				{companies.data.items.map((company) => (
					<CompanyRow
						key={company.id}
						company={company}
						team={team}
						tagById={tagById}
						onOpen={onOpen}
					/>
				))}
			</ul>
			<More next={companies.data.next} onMore={more}>
				<RowSkeleton />
			</More>
		</div>
	);
}

/**
 * One company, Linear's row (as issues/row.tsx): its logo and name, what it is about in grey (or,
 * while HarvestAPI is still being asked, that it is), then at the end its tags, its size, how
 * many leads work there, who has it, and the day it was followed. The assignee changes from its
 * own menu where it is; anywhere else on the row opens the company.
 *
 *   [N] Neuodev  Hiring, done well            (• Customer)  👥 11-50  👤 3  (j)  Nov 12
 *
 * The name is the row's button, stretched over the whole row (`after:inset-0`), so the row opens
 * it from the keyboard too; the menu sits above it (`z-10`) to take its own clicks. A new
 * assignee shows at once (hooks/optimistic/held.ts), until the list loads it; a refusal toasts
 * and shows the one before.
 */
function CompanyRow({
	company,
	team,
	tagById,
	onOpen,
}: {
	/** The company. */
	company: Company;
	/** The org's members, to pick its assignee; null until loaded. */
	team: Team | null;
	/** The org's company tags, by id, to name its own. */
	tagById: Map<SubjectTagId, SubjectTag>;
	/** Opens its page. */
	onOpen: (id: CompanyId) => void;
}) {
	const [assigneeId, hold, drop] = useHeld(company.assigneeId);
	const name = companyName(company);

	/** Shows the new assignee at once, then saves it; a refusal shows the one before. */
	async function assign(next: UserId | null) {
		hold(next);
		const saved = await toastFailure(api.assignCompany({ id: company.id, assigneeId: next }));
		if (!saved) drop();
	}

	return (
		<li className="relative flex h-9 items-center gap-2 rounded-sm px-3 hover:bg-hairline-soft">
			<Avatar label={name} url={company.logoUrl} size="xs" shape="square" />
			<button
				type="button"
				onClick={() => onOpen(company.id)}
				dir="auto"
				className="shrink-0 truncate text-start text-body-md text-ink outline-none after:absolute after:inset-0 focus-visible:after:outline-2 focus-visible:after:outline-link"
			>
				{name}
			</button>
			<About company={company} />
			<Tags ids={company.tagIds} tagById={tagById} />
			<Size range={company.employeeRange} />
			<LeadCount count={company.leadCount} />
			<Assignee team={team} assigneeId={assigneeId} onChange={assign} />
			<time
				dateTime={new Date(company.createdAt).toISOString()}
				title={`Followed ${date(company.createdAt)}`}
				className="w-14 shrink-0 text-end text-body-sm text-mute tabular-nums"
			>
				{shortDate(company.createdAt)}
			</time>
		</li>
	);
}

/**
 * What it is about, in grey after its name, taking the row's room: its tagline or industries;
 * while HarvestAPI is still being asked, that it is, fainter.
 */
function About({ company }: { company: Company }) {
	if (company.lookedUpAt === null) {
		return <span className="min-w-0 flex-1 truncate text-body-sm text-faint">Looking up…</span>;
	}
	const about = aboutOf(company);
	if (about === null) return <span className="flex-1" />;
	return (
		<span dir="auto" className="min-w-0 flex-1 truncate text-body-sm text-mute">
			{about}
		</span>
	);
}

/**
 * Its tags, as Linear's hairline pills with their dot, the first two and how many more; a tag
 * removed meanwhile is left out.
 *
 *   4 tags → 4 − 2 = 2 more: (• Customer) (• Hiring) +2
 */
function Tags({ ids, tagById }: { ids: SubjectTagId[]; tagById: Map<SubjectTagId, SubjectTag> }) {
	const tags = ids.map((id) => tagById.get(id)).filter(isDefined);
	if (tags.length === 0) return null;
	return (
		<span className="flex shrink-0 items-center gap-1">
			{tags.slice(0, SHOWN_TAGS).map((tag) => (
				<TagPill key={tag.id} name={tag.name} />
			))}
			<MoreTags count={tags.length - SHOWN_TAGS} />
		</span>
	);
}

/** One tag, a hairline pill with its dot: "(• Customer)", a long name cut short with "…". */
function TagPill({ name }: { name: string }) {
	return (
		<span className="flex h-6 max-w-32 items-center gap-1.5 rounded-full border border-hairline px-2 text-body-sm text-body">
			<span aria-hidden="true" className="size-2 shrink-0 rounded-full bg-mute" />
			<span dir="auto" className="truncate">
				{name}
			</span>
		</span>
	);
}

/** How many tags the row leaves out, "+2"; nothing when it shows them all. */
function MoreTags({ count }: { count: number }) {
	if (count <= 0) return null;
	return <span className="text-body-sm text-mute">+{count}</span>;
}

/** The size it declares, in grey with its icon: "👥 11-50"; nothing before it is known. */
function Size({ range }: { range: string | null }) {
	if (range === null) return null;
	return (
		<span
			title={`${range} employees`}
			className="flex shrink-0 items-center gap-1 text-body-sm text-mute tabular-nums"
		>
			<UsersRound className="size-3.5" aria-hidden="true" />
			{range}
		</span>
	);
}

/** How many of its people are leads, in grey with its icon: "👤 3"; nothing for none. */
function LeadCount({ count }: { count: number }) {
	if (count === 0) return null;
	return (
		<span
			title={plural(count, "lead", "leads")}
			className="flex shrink-0 items-center gap-1 text-body-sm text-mute tabular-nums"
		>
			<UserRound className="size-3.5" aria-hidden="true" />
			{count}
		</span>
	);
}

/**
 * Who has it, Linear's bare assignee menu: their disc, or the empty one for no one; the menu's
 * room kept while the team loads, so the row doesn't shift.
 */
function Assignee({
	team,
	assigneeId,
	onChange,
}: {
	team: Team | null;
	assigneeId: UserId | null;
	onChange: (assigneeId: UserId | null) => void;
}) {
	if (team === null) return <span className="size-7 shrink-0" />;
	return (
		<span className="relative z-10 flex">
			<AssigneePicker
				look="bare"
				assigneeId={assigneeId}
				members={team.members}
				me={team.me}
				onChange={onChange}
			/>
		</span>
	);
}

/**
 * The list with nothing in it: why, when a search or filter narrows it; else Linear's empty
 * state, saying what a company is for, with Follow company.
 */
function NoCompanies({ none, onFollow }: { none: string | null; onFollow: () => void }) {
	if (none !== null) return <p className="px-6 py-14 text-center text-body-md text-mute">{none}</p>;
	return (
		<EmptyState
			art={<BuildingArt />}
			title="No companies yet"
			text="Follow the companies you sell to, and link the leads who work there. Each company's details come from LinkedIn."
			action={
				<Button variant="ghost" icon={<Plus aria-hidden="true" />} onClick={onFollow}>
					Follow company
				</Button>
			}
		/>
	);
}

/** The list's shape while it loads: a few rows. */
function ListSkeleton() {
	return (
		<div className="flex flex-col px-2">
			<span className="sr-only">Loading the companies</span>
			<RowSkeleton />
			<RowSkeleton />
			<RowSkeleton />
		</div>
	);
}

/** One row's shape while it loads. */
function RowSkeleton() {
	return (
		<div className="flex h-9 items-center gap-2 px-3">
			<Skeleton className="size-4 rounded-sm" />
			<Skeleton className="h-3.5 w-40" />
			<Skeleton className="ms-auto h-3.5 w-24" />
		</div>
	);
}
