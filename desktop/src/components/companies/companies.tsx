import { type Company, type CompanyId, companyName, type UserId } from "@xsocial/common";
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
import { CircleUserRound, Plus } from "lucide-react";
import { useState } from "react";
import { z } from "zod";

import { type AccountStanding, api } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { BuildingArt } from "@/components/companies/art";
import { ANYONE, aboutOf, filterOf, MINE, NO_ONE, noneText } from "@/components/companies/facts";
import { FollowCompany } from "@/components/companies/follow";
import { CompanyPage } from "@/components/companies/page";
import { BarActions } from "@/components/frame";
import { memberOf, nameOf, ordered, type Team } from "@/components/issues/people";
import { loadedTeam, useTeam } from "@/components/issues/team";
import { MemberAvatar } from "@/components/org/avatar";
import { date, shortDate } from "@/format";
import { usePages } from "@/hooks/pages";
import { useRemembered } from "@/hooks/remembered";
import { useSettled } from "@/hooks/settled";

/** How long typing must pause before the search is asked of the native side, in milliseconds. */
const SETTLE_MS = 300;

/**
 * Leads › Companies, Linear's table: the companies the org follows, the latest followed first, a
 * page at a time as it scrolls (hooks/pages.ts), each row opening the company's page in the
 * table's place (page.tsx), "Companies" in the path going back. In the bar, the find (⌘F), the
 * filter button (F) holding the assignee, and "+ Follow company", the page's one primary action,
 * opening its dialog (follow.tsx).
 *
 *   Leads › Companies                  ╭ 🔍 Find in view… ╮  (≡)  (+ Follow company)
 *   Name                                         Industry       Size      Leads  Assignee  Added
 *   (N) Neuodev  Hiring, done well               Software       11-50         3  (j) jane  Nov 12
 *   (A) acme     Looking up on LinkedIn…                                     0  (o) omar  Nov 14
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
			<CompanyTable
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

/**
 * The table's columns, the same for its names and every row, so they line up: the name taking
 * what is left, then industry, size, leads, assignee and the day it was followed.
 */
const COLUMNS =
	"grid grid-cols-[minmax(0,1fr)_10rem_6rem_3.5rem_9rem_4rem] items-center gap-3 px-3";

/** The companies matching the search and filter, a page at a time; why none, when none do. */
function CompanyTable({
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
		(company) => company.id,
	);
	if (companies.state === "loading") return <TableSkeleton />;
	if (companies.state === "failed") return <Unavailable what="the companies" />;
	if (companies.data.items.length === 0) {
		return <NoCompanies none={noneText(search, assignee)} onFollow={onFollow} />;
	}
	return (
		<div className="flex flex-col px-2 pb-6">
			<Names />
			<ul className="flex flex-col gap-px">
				{companies.data.items.map((company) => (
					<CompanyRow key={company.id} company={company} team={team} onOpen={onOpen} />
				))}
			</ul>
			<More next={companies.data.next} onMore={more}>
				<RowSkeleton />
			</More>
		</div>
	);
}

/** The columns' names, in grey, staying at the top as the rows scroll under them. */
function Names() {
	return (
		<div
			aria-hidden="true"
			className={`sticky top-0 z-20 h-9 bg-canvas-elevated text-body-sm text-mute ${COLUMNS}`}
		>
			<span>Name</span>
			<span>Industry</span>
			<span>Size</span>
			<span className="text-end">Leads</span>
			<span>Assignee</span>
			<span className="text-end">Added</span>
		</div>
	);
}

/**
 * One company's row: its logo and name, its tagline in grey (or, while HarvestAPI is still being
 * asked, that it is), then its first industry, the size it declares, how many leads work there,
 * who it is assigned to and the day it was followed. The whole row opens it.
 */
function CompanyRow({
	company,
	team,
	onOpen,
}: {
	/** The company. */
	company: Company;
	/** The org's members, to name its assignee; null until loaded. */
	team: Team | null;
	/** Opens its page. */
	onOpen: (id: CompanyId) => void;
}) {
	const name = companyName(company);
	return (
		<li>
			<button
				type="button"
				onClick={() => onOpen(company.id)}
				className={`h-10 w-full cursor-pointer rounded-sm text-start text-body-sm text-body hover:bg-hairline-soft focus-visible:outline-2 focus-visible:outline-link ${COLUMNS}`}
			>
				<span className="flex min-w-0 items-center gap-2.5">
					<Avatar label={name} url={company.logoUrl} size="sm" />
					<span dir="auto" className="shrink-0 truncate text-label-sm text-ink">
						{name}
					</span>
					<About company={company} />
				</span>
				<span dir="auto" className="truncate">
					{company.industries.at(0)}
				</span>
				<span className="truncate tabular-nums">{company.employeeRange}</span>
				<span className="text-end tabular-nums">{company.leadCount}</span>
				<Assignee team={team} assigneeId={company.assigneeId} />
				<time
					dateTime={new Date(company.createdAt).toISOString()}
					title={`Followed ${date(company.createdAt)}`}
					className="text-end text-mute tabular-nums"
				>
					{shortDate(company.createdAt)}
				</time>
			</button>
		</li>
	);
}

/**
 * What it is about, in grey after its name: its tagline or industries; while HarvestAPI is still
 * being asked, that it is, fainter.
 */
function About({ company }: { company: Company }) {
	if (company.lookedUpAt === null) {
		return <span className="min-w-0 truncate text-faint">Looking up on LinkedIn…</span>;
	}
	const about = aboutOf(company);
	if (about === null) return null;
	return (
		<span dir="auto" className="min-w-0 truncate text-mute">
			{about}
		</span>
	);
}

/** Its assignee's disc and name; an empty cell for no one, or while the team loads. */
function Assignee({ team, assigneeId }: { team: Team | null; assigneeId: UserId | null }) {
	const member = team === null ? null : memberOf(team.members, assigneeId);
	if (member === null) return <span />;
	return (
		<span className="flex min-w-0 items-center gap-1.5">
			<MemberAvatar member={member} size="xs" />
			<span className="truncate">{nameOf(member)}</span>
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

/** The table's shape while it loads: its columns' names and a few rows. */
function TableSkeleton() {
	return (
		<div className="flex flex-col px-2">
			<span className="sr-only">Loading the companies</span>
			<div className="flex h-9 items-center px-3">
				<Skeleton className="h-3 w-12" />
			</div>
			<RowSkeleton />
			<RowSkeleton />
			<RowSkeleton />
		</div>
	);
}

/** One row's shape while it loads. */
function RowSkeleton() {
	return (
		<div className="flex h-10 items-center gap-3 px-3">
			<Skeleton className="size-6 rounded-full" />
			<Skeleton className="h-3.5 w-40" />
			<Skeleton className="ms-auto h-3.5 w-24" />
		</div>
	);
}
