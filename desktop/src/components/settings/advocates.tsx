import type { UserId } from "@xsocial/common";
import {
	Avatar,
	Button,
	Checkbox,
	FilterBar,
	type FilterGroup,
	FilterMenu,
	IconButton,
	ModeButton,
	Skeleton,
	TEXTAREA,
} from "@xsocial/ui";
import { cva } from "class-variance-authority";
import {
	Building2,
	CircleCheck,
	Heart,
	KeyRound,
	MessageSquare,
	Pause,
	Pencil,
	Repeat2,
	UserPlus,
} from "lucide-react";
import { type FormEvent, type ReactNode, startTransition, useOptimistic, useState } from "react";

import {
	type AccountStanding,
	type Advocate,
	type AdvocateChange,
	type AdvocatePart,
	api,
	type Member,
	type Org,
	type PubloraAccount,
	type PubloraKey,
	toastFailure,
} from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { orgOf } from "@/components/org/org";
import { Block, Group } from "@/components/settings/card";
import { signedUserOf } from "@/components/settings/publora";
import {
	type AdvocateListChange,
	ANY_KEY,
	ANY_OWNER,
	applyAdvocateChange,
	buildRoster,
	CHOSEN_FILTERS,
	type ChosenFilter,
	isFiltered,
	isLastPart,
	isPaused,
	isPendingAdvocate,
	listChoosableIds,
	makePendingAdvocate,
	mayManage,
	NO_FILTERS,
	NO_OWNER,
	ORG_OWNER,
	type RosterFilters,
	type RosterRow,
} from "@/components/settings/roster";
import { type Loaded, useCommand } from "@/hooks/command";

/** The most characters of `about`, as the API keeps it. */
const MAX_ABOUT = 1000;

/**
 * Settings → Advocates (docs/advocacy.md, §3 and §8): every LinkedIn account of the org's, across
 * every key, a row each; ticked, it is an advocate, engaging on the org's posts with the parts it
 * commits to. An admin manages any; a member only their own account's. Every change shows at once
 * (roster.ts), held until the advocates load again, which undoes what the app refused (a toast
 * says why).
 *
 *   Advocates                                  (≡)  [👤+ Choose 2]
 *   [☑] (JD) Jane Doe     The org        (♡)(💬)(↻)  (⏸)  (✎)
 *   [☑] (TR) Tom Reed     Omar           (♡)(💬) ↻   (⏸)  (✎)      ← opted out of reposts
 *   [☐] (SA) Sara Ali     Nobody yet
 */
export function Advocates({ account }: { account: AccountStanding }) {
	const org = orgOf(account);
	const userId = signedUserOf(account);
	if (org === null || userId === null) return <Unavailable what="the org's advocates" />;
	return <OrgAdvocates org={org} userId={userId} />;
}

/**
 * Shows a change to the advocates at once (`shown`), runs its command (a refusal a toast), then
 * holds `shown` until the advocates load again.
 *
 *   changeAdvocates({ kind: "removed", id }, () => api.removeAdvocate(id));
 */
type ChangeAdvocates = (shown: AdvocateListChange, command: () => Promise<unknown>) => void;

/** Who sees the page: whether they are an admin, and their id, to tell their own accounts. */
type Viewer = { isAdmin: boolean; userId: UserId };

/** The page, for the org `org` and the signed-in user `userId`. */
function OrgAdvocates({ org, userId }: { org: Org; userId: UserId }) {
	const [filters, setFilters] = useState<RosterFilters>(NO_FILTERS);
	const [accounts] = useCommand(() => api.publoraAccounts({ platform: "linkedin" }), "", {
		topics: ["settings"],
	});
	const [loadedAdvocates, reloadAdvocates] = useCommand(api.advocates, "", {
		topics: ["advocates"],
	});
	const [keys] = useCommand(api.publoraKeys, "", { topics: ["settings"] });
	const [members] = useCommand(() => api.orgMembers(org.id), org.id, { topics: ["members"] });
	const [advocates, showAdvocateChange] = useOptimistic(
		loadedAdvocates,
		applyAdvocateChangeToLoaded,
	);
	const viewer: Viewer = { isAdmin: org.role === "admin", userId };

	const changeAdvocates: ChangeAdvocates = (shown, command) => {
		startTransition(async () => {
			showAdvocateChange(shown);
			await toastFailure(command());
			await reloadAdvocates();
		});
	};
	const filterGroups = buildFilterGroups({ filters, onFilters: setFilters, keys, members });
	return (
		<Group
			title="Advocates"
			help="The org's people engaging on its posts: tick a LinkedIn account to make it an advocate, reacting, commenting and reposting on each post until they opt out of a part. An admin chooses anyone, on their word; a member only their own account."
		>
			<Block>
				<div className="flex items-center justify-end gap-2">
					<FilterMenu groups={filterGroups} />
					<ChooseShown
						accounts={accounts}
						advocates={advocates}
						filters={filters}
						viewer={viewer}
						changeAdvocates={changeAdvocates}
					/>
				</div>
			</Block>
			<FilterBar groups={filterGroups} />
			<Roster
				accounts={accounts}
				advocates={advocates}
				filters={filters}
				members={members}
				viewer={viewer}
				changeAdvocates={changeAdvocates}
			/>
		</Group>
	);
}

/** The advocates loaded with `change` shown on them; still loading or failed, as they are. */
function applyAdvocateChangeToLoaded(
	advocates: Loaded<Advocate[]>,
	change: AdvocateListChange,
): Loaded<Advocate[]> {
	if (advocates.state !== "ready") return advocates;
	return { state: "ready", data: applyAdvocateChange(advocates.data, change) };
}

// --- Filters --------------------------------------------------------------------------------

/** What each value of the chosen filter is called in its menu. */
const CHOSEN_LABELS: Record<ChosenFilter, string> = {
	all: "Every account",
	chosen: "Advocates",
	unchosen: "Not advocates",
};

/**
 * The roster's filters, Linear's: whether an account is an advocate, a key reaching it, and whose
 * it is; the keys' and owners' only once they load.
 */
function buildFilterGroups({
	filters,
	onFilters,
	keys,
	members,
}: {
	filters: RosterFilters;
	onFilters: (filters: RosterFilters) => void;
	keys: Loaded<PubloraKey[]>;
	members: Loaded<Member[]>;
}): FilterGroup[] {
	const chosenGroup: FilterGroup = {
		label: "Advocate",
		icon: <CircleCheck aria-hidden="true" />,
		options: CHOSEN_FILTERS.map((value) => ({ value, label: CHOSEN_LABELS[value], count: null })),
		value: filters.chosen,
		all: "all",
		onChange: (value) => onFilters({ ...filters, chosen: parseChosenFilter(value) }),
	};
	const keyGroup: FilterGroup = {
		label: "Key",
		icon: <KeyRound aria-hidden="true" />,
		options: [
			{ value: ANY_KEY, label: "Any key", count: null },
			...listLoaded(keys).map((key) => ({ value: key.id, label: key.name, count: null })),
		],
		value: filters.key,
		all: ANY_KEY,
		onChange: (value) => onFilters({ ...filters, key: value }),
	};
	const ownerGroup: FilterGroup = {
		label: "Owner",
		icon: <Building2 aria-hidden="true" />,
		options: [
			{ value: ANY_OWNER, label: "Anyone's", count: null },
			{ value: ORG_OWNER, label: "The org's", count: null },
			{ value: NO_OWNER, label: "Nobody's yet", count: null },
			...listLoaded(members).map((member) => ({
				value: member.userId,
				label: member.name,
				count: null,
			})),
		],
		value: filters.owner,
		all: ANY_OWNER,
		onChange: (value) => onFilters({ ...filters, owner: value }),
	};
	return [chosenGroup, keyGroup, ownerGroup];
}

/** The chosen filter a menu value names; every account for one the menu never gives. */
function parseChosenFilter(value: string): ChosenFilter {
	return CHOSEN_FILTERS.find((chosen) => chosen === value) ?? "all";
}

/** What was loaded, or none while it loads or if it could not be. */
function listLoaded<T>(loaded: Loaded<T[]>): T[] {
	if (loaded.state !== "ready") return [];
	return loaded.data;
}

// --- Choosing -------------------------------------------------------------------------------

/**
 * The page's one primary action: makes every account shown that is no advocate yet, and the
 * user's to manage, an advocate at once, all parts on; disabled while there is none.
 *
 *   [👤+ Choose 2]
 */
function ChooseShown({
	accounts,
	advocates,
	filters,
	viewer,
	changeAdvocates,
}: {
	accounts: Loaded<PubloraAccount[]>;
	advocates: Loaded<Advocate[]>;
	filters: RosterFilters;
	viewer: Viewer;
	changeAdvocates: ChangeAdvocates;
}) {
	const shownRows = buildRoster({
		accounts: listLoaded(accounts),
		advocates: listLoaded(advocates),
		filters,
	});
	const accountIds = listChoosableIds({ rows: shownRows, ...viewer });

	/** Shows them chosen at once, then chooses them. */
	function choose() {
		const chosenAt = Date.now();
		const pendingAdvocates = accountIds.map((accountId) =>
			makePendingAdvocate({ accountId, by: viewer.userId, at: chosenAt }),
		);
		changeAdvocates({ kind: "chosen", advocates: pendingAdvocates }, () =>
			api.addAdvocates(accountIds),
		);
	}

	return (
		<Button
			variant="primary"
			icon={<UserPlus aria-hidden="true" />}
			disabled={accountIds.length === 0}
			onClick={choose}
		>
			{labelChooseButton(accountIds.length)}
		</Button>
	);
}

/** The button's label by how many it chooses: "Choose 1", "Choose 14"; "Choose" for none. */
function labelChooseButton(count: number): string {
	if (count === 0) return "Choose";
	return `Choose ${count}`;
}

// --- The roster -----------------------------------------------------------------------------

/**
 * The roster's rows: a skeleton while the accounts or advocates load, a note when they could not
 * be (a toast says why), and where accounts come from while none shows.
 */
function Roster({
	accounts,
	advocates,
	filters,
	members,
	viewer,
	changeAdvocates,
}: {
	accounts: Loaded<PubloraAccount[]>;
	advocates: Loaded<Advocate[]>;
	filters: RosterFilters;
	members: Loaded<Member[]>;
	viewer: Viewer;
	changeAdvocates: ChangeAdvocates;
}) {
	if (accounts.state === "loading" || advocates.state === "loading") {
		return (
			<Block>
				<Skeleton className="h-24 w-full" label="Loading the advocates" />
			</Block>
		);
	}
	if (accounts.state === "failed" || advocates.state === "failed") {
		return (
			<Block>
				<Unavailable what="the advocates" />
			</Block>
		);
	}
	const shownRows = buildRoster({ accounts: accounts.data, advocates: advocates.data, filters });
	if (shownRows.length === 0) return <NoRows filtered={isFiltered(filters)} />;
	return (
		<ul className="flex flex-col">
			{shownRows.map((row) => (
				<RosterItem
					key={row.account.id}
					row={row}
					members={members}
					viewer={viewer}
					changeAdvocates={changeAdvocates}
				/>
			))}
		</ul>
	);
}

/** What shows when no row does: none the filters leave, or no LinkedIn account at all. */
function NoRows({ filtered }: { filtered: boolean }) {
	if (filtered) {
		return (
			<Block>
				<p className="text-body-sm text-mute">No account matches these filters.</p>
			</Block>
		);
	}
	return (
		<Block>
			<p className="text-body-sm text-mute">
				No LinkedIn accounts yet: connect them on app.publora.com, then add its key in Settings →
				Publora.
			</p>
		</Block>
	);
}

/** How a row reads: greyed while its advocate is paused. */
const rosterRowClass = cva("flex min-h-12 items-center gap-3 py-2 text-body-md", {
	variants: { paused: { true: "opacity-60", false: "" } },
});

/**
 * One account, one line: its box (ticked, an advocate), its picture and name, whose it is in grey;
 * for an advocate, the parts they commit to, a pause and their `about`'s pencil, which opens its
 * form under the line. Controls the user may not use show their state, faded.
 */
function RosterItem({
	row,
	members,
	viewer,
	changeAdvocates,
}: {
	row: RosterRow;
	members: Loaded<Member[]>;
	viewer: Viewer;
	changeAdvocates: ChangeAdvocates;
}) {
	const [editingAbout, setEditingAbout] = useState(false);
	const isManageable = mayManage({ ...viewer, account: row.account });
	const accountDisplayName = nameAccount(row.account);
	return (
		<li className="flex flex-col">
			<div className={rosterRowClass({ paused: isPaused(row) })}>
				<ChosenBox
					row={row}
					accountDisplayName={accountDisplayName}
					isManageable={isManageable}
					viewer={viewer}
					changeAdvocates={changeAdvocates}
				/>
				<Avatar label={accountDisplayName} url={row.account.pictureUrl} size="sm" />
				<span className="flex min-w-0 flex-1 items-baseline gap-2">
					<bdi className="max-w-[50%] shrink-0 truncate text-ink">{accountDisplayName}</bdi>
					<span className="truncate text-body-sm text-mute">{nameOwner(row.account, members)}</span>
				</span>
				<AdvocateControls
					advocate={row.advocate}
					isManageable={isManageable}
					changeAdvocates={changeAdvocates}
					onEditAbout={() => setEditingAbout(true)}
				/>
			</div>
			<AboutEditor
				advocate={row.advocate}
				open={editingAbout}
				changeAdvocates={changeAdvocates}
				onDone={() => setEditingAbout(false)}
			/>
		</li>
	);
}

/** An account by the name Publora gave it, else its handle, else Publora's id. */
function nameAccount(account: PubloraAccount): string {
	if (account.name !== null) return account.name;
	if (account.username !== null) return account.username;
	return account.platformId;
}

/** Whose the account is, by name: "The org", a member's name, "Nobody yet". */
function nameOwner(account: PubloraAccount, members: Loaded<Member[]>): string {
	if (account.owner === null) return "Nobody yet";
	if (account.owner.kind === "org") return "The org";
	const memberId = account.owner.memberId;
	const ownerMember = listLoaded(members).find((member) => member.userId === memberId);
	if (ownerMember === undefined) return "A member";
	return ownerMember.name;
}

/**
 * The row's box: ticked while the account is an advocate. Ticking chooses it, every part on;
 * unticking removes its advocate. Disabled for an account the user may not manage, or an advocate
 * just chosen, until it is saved.
 */
function ChosenBox({
	row,
	accountDisplayName,
	isManageable,
	viewer,
	changeAdvocates,
}: {
	row: RosterRow;
	accountDisplayName: string;
	isManageable: boolean;
	viewer: Viewer;
	changeAdvocates: ChangeAdvocates;
}) {
	const advocate = row.advocate;
	const isPending = advocate !== null && isPendingAdvocate(advocate);

	/** Chooses the account, or removes its advocate, shown at once. */
	function toggleChosen(checked: boolean) {
		if (checked) {
			const accountId = row.account.id;
			const chosenAdvocate = makePendingAdvocate({ accountId, by: viewer.userId, at: Date.now() });
			changeAdvocates({ kind: "chosen", advocates: [chosenAdvocate] }, () =>
				api.addAdvocates([accountId]),
			);
			return;
		}
		if (advocate === null) return;
		changeAdvocates({ kind: "removed", id: advocate.id }, () => api.removeAdvocate(advocate.id));
	}

	return (
		<Checkbox
			checked={advocate !== null}
			disabled={!isManageable || isPending}
			onChange={toggleChosen}
			label={`${accountDisplayName} is an advocate`}
		/>
	);
}

/** Each part's icon and name, as its toggle shows them. */
const PART_LOOKS: Record<AdvocatePart, { icon: ReactNode; name: string }> = {
	reacts: { icon: <Heart aria-hidden="true" />, name: "Reacts" },
	comments: { icon: <MessageSquare aria-hidden="true" />, name: "Comments" },
	reposts: { icon: <Repeat2 aria-hidden="true" />, name: "Reposts" },
};

/** The parts in the order their toggles show. */
const PARTS: AdvocatePart[] = ["reacts", "comments", "reposts"];

/**
 * An advocate's controls: a toggle per part (filled while they commit to it; the last one on
 * stays), the pause, and the pencil opening their `about`. None for an account that is no
 * advocate, or one just chosen, until it is saved.
 */
function AdvocateControls({
	advocate,
	isManageable,
	changeAdvocates,
	onEditAbout,
}: {
	advocate: Advocate | null;
	isManageable: boolean;
	changeAdvocates: ChangeAdvocates;
	onEditAbout: () => void;
}) {
	if (advocate === null || isPendingAdvocate(advocate)) return null;

	/** Shows `advocateChange` on the advocate at once, then saves it. */
	function saveAdvocateChange(advocateChange: AdvocateChange) {
		if (advocate === null) return;
		const advocateId = advocate.id;
		changeAdvocates(
			{ kind: "changed", id: advocateId, change: advocateChange, at: Date.now() },
			() => api.updateAdvocate({ id: advocateId, change: advocateChange }),
		);
	}

	const isAdvocatePaused = advocate.pausedAt !== null;
	return (
		<span className="flex shrink-0 items-center gap-1">
			{PARTS.map((part) => (
				<PartToggle
					key={part}
					advocate={advocate}
					part={part}
					isManageable={isManageable}
					onChange={saveAdvocateChange}
				/>
			))}
			<span className="mx-1 h-4 w-px bg-hairline" />
			<ModeButton
				label={isAdvocatePaused ? "Paused" : "Pause"}
				hint="On leave: left out of new boosts until brought back."
				icon={<Pause aria-hidden="true" />}
				active={isAdvocatePaused}
				disabled={!isManageable}
				onClick={() => saveAdvocateChange({ paused: !isAdvocatePaused })}
			/>
			<IconButton
				label="Who they are"
				hint={describeAbout(advocate)}
				icon={<Pencil aria-hidden="true" />}
				disabled={!isManageable}
				onClick={onEditAbout}
			/>
		</span>
	);
}

/**
 * One part's toggle, filled while the advocate commits to it; pressed, they opt in or out. The
 * last part on can't be turned off, as the API keeps one at least.
 */
function PartToggle({
	advocate,
	part,
	isManageable,
	onChange,
}: {
	advocate: Advocate;
	part: AdvocatePart;
	isManageable: boolean;
	onChange: (change: AdvocateChange) => void;
}) {
	const partLook = PART_LOOKS[part];
	const isCommitted = advocate[part];
	const isOnlyPartOn = isLastPart(advocate, part);
	return (
		<ModeButton
			label={partLook.name}
			hint={describePartToggle({ isCommitted, isOnlyPartOn })}
			icon={partLook.icon}
			active={isCommitted}
			disabled={!isManageable || isOnlyPartOn}
			onClick={() => onChange({ [part]: !isCommitted })}
		/>
	);
}

/** A part toggle's hint: what pressing it does, or why it can't be turned off. */
function describePartToggle({
	isCommitted,
	isOnlyPartOn,
}: {
	isCommitted: boolean;
	isOnlyPartOn: boolean;
}): string {
	if (isOnlyPartOn) return "Their one part: an advocate commits to one at least.";
	if (isCommitted) return "On each of the org's posts. Press to opt them out.";
	return "Opted out. Press to opt them in.";
}

/** What the form starts from: what is saved of them, or nothing. */
function readSavedAbout(advocate: Advocate): string {
	if (advocate.about === null) return "";
	return advocate.about;
}

/** The pencil's hint: what is said of them, or that nothing is yet. */
function describeAbout(advocate: Advocate): string {
	if (advocate.about === null) return "Nothing yet: say who they are and how they write.";
	return advocate.about;
}

/** The `about` form under an advocate's row, while open; nothing for an account no advocate. */
function AboutEditor({
	advocate,
	open,
	changeAdvocates,
	onDone,
}: {
	advocate: Advocate | null;
	open: boolean;
	changeAdvocates: ChangeAdvocates;
	/** Closes the form. */
	onDone: () => void;
}) {
	if (!open || advocate === null) return null;
	return <AboutForm advocate={advocate} changeAdvocates={changeAdvocates} onDone={onDone} />;
}

/**
 * Who the advocate is and how they write, for the comments written in their name, starting from
 * what is saved as it opens. Saved, it shows at once and closes; blank forgets it.
 */
function AboutForm({
	advocate,
	changeAdvocates,
	onDone,
}: {
	advocate: Advocate;
	changeAdvocates: ChangeAdvocates;
	onDone: () => void;
}) {
	const [about, setAbout] = useState(readSavedAbout(advocate));
	const advocateId = advocate.id;

	/** Closes the form and shows what was written at once, then saves it. */
	function saveAbout(event: FormEvent) {
		event.preventDefault();
		onDone();
		const aboutChange: AdvocateChange = { about };
		changeAdvocates({ kind: "changed", id: advocateId, change: aboutChange, at: Date.now() }, () =>
			api.updateAdvocate({ id: advocateId, change: aboutChange }),
		);
	}

	return (
		<form onSubmit={saveAbout} className="mb-2 ms-6 flex flex-col gap-2">
			<textarea
				aria-label="Who they are and how they write"
				dir="auto"
				rows={3}
				maxLength={MAX_ABOUT}
				value={about}
				placeholder="Head of Sales, 12 years in logistics; short, warm, no emoji"
				onChange={(event) => setAbout(event.currentTarget.value)}
				className={TEXTAREA}
			/>
			<div className="flex gap-2">
				<Button variant="primary" type="submit">
					Save
				</Button>
				<Button variant="ghost" onClick={onDone}>
					Cancel
				</Button>
			</div>
		</form>
	);
}
