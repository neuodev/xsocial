import {
	type MemberStrategy,
	MemberStrategySchema,
	type Pillar,
	type Strategy,
	StrategySchema,
	type Task,
	type Version,
	type VersionedMemberStrategy,
	type VersionedStrategy,
} from "@xsocial/common";
import { Skeleton } from "@xsocial/ui";
import { Building2 } from "lucide-react";
import { type ReactNode, useState } from "react";

import { type AccountStanding, api, type Member, type Org } from "@/api";
import { ACCOUNT_TOPICS } from "@/changes";
import { Unavailable } from "@/components/common/unavailable";
import { AboutCard, InstructionsCard, PicksCard } from "@/components/content/strategy/about";
import { Bar, type BarDrafting, type Peek } from "@/components/content/strategy/bar";
import { BriefPeek } from "@/components/content/strategy/brief";
import { startOf, useDrafting } from "@/components/content/strategy/drafting";
import { ExamplesCard } from "@/components/content/strategy/examples";
import { Editing, Section } from "@/components/content/strategy/fields";
import { withoutBlankMemberRows, withoutBlankRows } from "@/components/content/strategy/form";
import { GoalsCard } from "@/components/content/strategy/goals";
import { History } from "@/components/content/strategy/history";
import { fillStrategy } from "@/components/content/strategy/live";
import { MessagingCard } from "@/components/content/strategy/messaging";
import { Pillars } from "@/components/content/strategy/pillars";
import { AudiencesCard, PositioningCard } from "@/components/content/strategy/positioning";
import { StyleCard } from "@/components/content/strategy/style";
import { VoiceCard } from "@/components/content/strategy/voice";
import { MemberAvatar } from "@/components/org/avatar";
import { ROLE_LABELS } from "@/components/org/members";
import { current } from "@/components/org/org";
import { type Loaded, useCommand } from "@/hooks/command";
import { useLive } from "@/live/item";

// Whose strategy is open: the org's, or one of its members'.
type Whose = { kind: "org" } | { kind: "member"; member: Member };

// The Strategy page (docs/strategy.md, §10): the one source of everything written for the org and
// its members, the org's above each member's. Two panes, as Runs has: on the left, the org, then
// its members; on the right, the strategy of the one picked, edited where it shows. The org's is
// its admins' to edit, a member's their own; every member reads every one. Save, in the bar while
// something changed, keeps it as a new version (refused, with why in a toast, past its limits).
//
//   ┌ Org ─────────────────────┬──────────────────────────────────────────────────┐
//   │ ▣ Acme          Above all │ Acme                                             │
//   │ Members                   │ The org's strategy · Version 3                   │
//   │ (JD) jane@acme.com  You   │                                                  │
//   │ (OM) omar@acme.com Member │ Positioning                                      │
//   │                           │ One-liner     Payroll for teams of 5–200 …       │
//   └───────────────────────────┴──────────────────────────────────────────────────┘
export function StrategyPage() {
	const [account] = useCommand(api.account, "", { topics: ACCOUNT_TOPICS, quiet: true });
	if (account.state === "loading") return <Loading />;
	if (account.state === "failed") return <Unavailable what="the strategies" />;
	const signed = signedOf(account.data);
	if (signed === null) return <Unavailable what="the strategies" />;
	return <Panes org={signed.org} userId={signed.userId} />;
}

// The org this device works in and who is signed in; null while signed out or unreachable.
function signedOf(account: AccountStanding): { org: Org; userId: string } | null {
	if (account.state !== "signed-in") return null;
	const org = current(account);
	if (org === null) return null;
	return { org, userId: account.user.id };
}

function Panes({ org, userId }: { org: Org; userId: string }) {
	const [whose, setWhose] = useState<Whose>({ kind: "org" });
	const [members] = useCommand(() => api.orgMembers(org.id), org.id, { topics: ["members"] });
	return (
		<div className="flex h-full">
			<aside
				aria-label="Whose strategy"
				className="flex w-80 shrink-0 flex-col overflow-y-auto border-hairline border-e"
			>
				<Heading>Org</Heading>
				<OrgRow org={org} open={whose.kind === "org"} onOpen={() => setWhose({ kind: "org" })} />
				<Heading>Members</Heading>
				<MemberRows
					members={members}
					userId={userId}
					open={whose}
					onOpen={(member) => setWhose({ kind: "member", member })}
				/>
			</aside>
			<Opened whose={whose} org={org} userId={userId} nameOf={namesOf(members)} />
		</div>
	);
}

// A heading over the left pane's rows, as Runs heads its list.
function Heading({ children }: { children: ReactNode }) {
	return (
		<div className="flex h-10 shrink-0 items-center border-hairline border-y bg-hairline-soft px-5 first:border-t-0">
			<span className="text-label-sm text-ink">{children}</span>
		</div>
	);
}

// The org's row: its name, and that its strategy is above every member's.
function OrgRow({ org, open, onOpen }: { org: Org; open: boolean; onOpen: () => void }) {
	return (
		<Row open={open} onOpen={onOpen}>
			<span className="flex size-6 shrink-0 items-center justify-center rounded-full bg-hairline-soft text-mute">
				<Building2 aria-hidden="true" className="size-3.5" />
			</span>
			<span dir="auto" className="min-w-0 flex-1 truncate text-ink">
				{org.name}
			</span>
			<span className="shrink-0 text-body-sm text-mute">Above all</span>
		</Row>
	);
}

function MemberRows({
	members,
	userId,
	open,
	onOpen,
}: {
	members: Loaded<Member[]>;
	userId: string;
	open: Whose;
	onOpen: (member: Member) => void;
}) {
	if (members.state === "loading") return <RowsLoading />;
	if (members.state === "failed") return <Unavailable what="the members" />;
	return (
		<ul className="divide-y divide-hairline">
			{members.data.map((member) => (
				<MemberRow
					key={member.userId}
					member={member}
					you={member.userId === userId}
					open={open.kind === "member" && open.member.userId === member.userId}
					onOpen={() => onOpen(member)}
				/>
			))}
		</ul>
	);
}

// A member's row: their initials, their email, "You" for the user, their role.
function MemberRow({
	member,
	you,
	open,
	onOpen,
}: {
	member: Member;
	you: boolean;
	open: boolean;
	onOpen: () => void;
}) {
	return (
		<li>
			<Row open={open} onOpen={onOpen}>
				<MemberAvatar member={member} size="sm" />
				<span className="min-w-0 flex-1 truncate text-ink">{member.name}</span>
				<You you={you} />
				<span className="shrink-0 text-body-sm text-mute">{ROLE_LABELS[member.role]}</span>
			</Row>
		</li>
	);
}

function You({ you }: { you: boolean }) {
	if (!you) return null;
	return <span className="shrink-0 text-body-sm text-faint">You</span>;
}

// A row of the left pane, filled while open, lighter on hover, as Runs' rows are.
function Row({
	open,
	onOpen,
	children,
}: {
	open: boolean;
	onOpen: () => void;
	children: ReactNode;
}) {
	return (
		<button
			type="button"
			aria-current={open ? "true" : undefined}
			onClick={onOpen}
			className={`flex h-11 w-full cursor-pointer items-center gap-3 px-5 text-start text-body-md transition-colors ${rowColor(open)}`}
		>
			{children}
		</button>
	);
}

function rowColor(open: boolean): string {
	if (open) return "bg-hairline";
	return "hover:bg-hairline-soft";
}

// The rows' shape while the members load.
function RowsLoading() {
	return (
		<div className="divide-y divide-hairline">
			<span className="sr-only">Loading the members</span>
			<RowSkeleton />
			<RowSkeleton />
		</div>
	);
}

function RowSkeleton() {
	return (
		<div className="flex h-11 items-center gap-3 px-5">
			<Skeleton className="size-6 rounded-full" />
			<Skeleton className="h-4 w-40" />
		</div>
	);
}

// The right pane: the strategy of whoever is open.
function Opened({
	whose,
	org,
	userId,
	nameOf,
}: {
	whose: Whose;
	org: Org;
	userId: string;
	nameOf: (userId: string) => string;
}) {
	if (whose.kind === "org") return <OrgOpened org={org} nameOf={nameOf} />;
	if (whose.member.userId === userId) return <OwnOpened member={whose.member} nameOf={nameOf} />;
	return <TheirsOpened member={whose.member} nameOf={nameOf} />;
}

// The org's strategy, editable for an admin, from what they are editing of it if anything.
function OrgOpened({ org, nameOf }: { org: Org; nameOf: (userId: string) => string }) {
	const admin = org.role === "admin";
	const [orgStrategy] = useCommand(api.strategy, "", { topics: ["strategy"] });
	const [draft] = useCommand(draftOf(admin, api.strategyDraft), String(admin), {
		topics: ["strategy"],
	});
	if (orgStrategy.state === "loading" || draft.state === "loading") return <PaneLoading />;
	if (orgStrategy.state === "failed")
		return (
			<Pane>
				<Unavailable what="the org's strategy" />
			</Pane>
		);
	return (
		<OrgEditor
			key={versionKey(orgStrategy.data.version)}
			org={org}
			saved={orgStrategy.data}
			draft={startOf(readyOrNull(draft), orgStrategy.data.version)}
			admin={admin}
			nameOf={nameOf}
		/>
	);
}

// The user's own strategy, theirs to edit, from what they are editing of it if anything, with
// the org's pillars to pick from.
function OwnOpened({ member, nameOf }: { member: Member; nameOf: (userId: string) => string }) {
	const [ownStrategy] = useCommand(api.ownStrategy, "", { topics: ["strategy"] });
	const [draft] = useCommand(api.ownStrategyDraft, "", { topics: ["strategy"] });
	const [orgStrategy] = useCommand(api.strategy, "", { topics: ["strategy"] });
	if (ownStrategy.state === "loading" || draft.state === "loading") return <PaneLoading />;
	if (ownStrategy.state === "failed")
		return (
			<Pane>
				<Unavailable what="your strategy" />
			</Pane>
		);
	return (
		<MemberEditor
			key={versionKey(ownStrategy.data.version)}
			member={member}
			saved={ownStrategy.data}
			draft={startOf(readyOrNull(draft), ownStrategy.data.version)}
			orgPillars={pillarsOf(orgStrategy)}
			mine
			nameOf={nameOf}
		/>
	);
}

// What loads the draft: the org's for its admins, who alone edit it; none for anyone else.
function draftOf<T>(editing: boolean, load: () => Promise<T | null>): () => Promise<T | null> {
	if (!editing) return async () => null;
	return load;
}

// A draft as loaded: none while it could not be (its toast says why), so the form starts from
// what is published.
function readyOrNull<T>(loaded: Loaded<T | null>): T | null {
	if (loaded.state !== "ready") return null;
	return loaded.data;
}

// Another member's strategy, to read: only they save it.
function TheirsOpened({ member, nameOf }: { member: Member; nameOf: (userId: string) => string }) {
	const [theirStrategy] = useCommand(() => api.memberStrategy(member.userId), member.userId, {
		topics: ["strategy"],
	});
	const [orgStrategy] = useCommand(api.strategy, "", { topics: ["strategy"] });
	if (theirStrategy.state === "loading") return <PaneLoading />;
	if (theirStrategy.state === "failed")
		return (
			<Pane>
				<Unavailable what="their strategy" />
			</Pane>
		);
	return (
		<MemberEditor
			key={`${member.userId}:${versionKey(theirStrategy.data.version)}`}
			member={member}
			saved={theirStrategy.data}
			draft={null}
			orgPillars={pillarsOf(orgStrategy)}
			mine={false}
			nameOf={nameOf}
		/>
	);
}

// What names a saved version, so a new one (saved here or elsewhere) starts the form afresh from
// it, and what is being edited stays through every other change.
function versionKey(version: Version | null): string {
	if (version === null) return "unsaved";
	return version.id;
}

// The org's pillars a member may pick; none while they load.
function pillarsOf(org: Loaded<VersionedStrategy>): Pillar[] {
	if (org.state !== "ready") return [];
	return org.data.strategy.pillars;
}

function OrgEditor({
	org,
	saved,
	draft,
	admin,
	nameOf,
}: {
	org: Org;
	saved: VersionedStrategy;
	draft: Strategy | null;
	admin: boolean;
	nameOf: (userId: string) => string;
}) {
	// Written live by the org's admins (live.ts); read by the other members as saved.
	const item = admin ? { kind: "org-strategy" as const, id: org.id } : null;
	const live = useLive(item, (doc) => fillStrategy(doc, draft ?? saved.strategy));
	const drafting = useDrafting({
		published: saved.strategy,
		draft,
		saveDraft: api.saveStrategyDraft,
		discardDraft: api.discardStrategyDraft,
		publish: (strategy: Strategy) => api.saveStrategy(withoutBlankRows(strategy)),
		live,
		schema: StrategySchema,
	});
	const { edited } = drafting;
	const [peek, setPeek] = useState<Peek>("none");
	const set = (part: Partial<Strategy>) => drafting.edit({ ...edited, ...part });
	return (
		<Pane>
			<Bar
				drafting={draftingIf(admin, drafting)}
				onPeek={setPeek}
				setup={setupIf(admin, ORG_SETUP)}
				live={item}
			/>
			<BriefPeek open={peek === "brief"} onClose={() => setPeek("none")} tasks={ORG_TASKS} />
			<History
				open={peek === "history"}
				onClose={() => setPeek("none")}
				load={api.strategyVersions}
				listKey="org"
				nameOf={nameOf}
				onRestore={restoreIf(admin, drafting.edit)}
				onDelete={deleteIf(admin, api.deleteStrategyVersion)}
			/>
			<Title name={org.name} about={orgAbout(saved.version, admin, drafting.dirty)} />
			<Editing.Provider value={admin}>
				<PositioningCard
					positioning={edited.positioning}
					onChange={(positioning) => set({ positioning })}
				/>
				<AudiencesCard audiences={edited.audiences} onChange={(audiences) => set({ audiences })} />
				<MessagingCard messaging={edited.messaging} onChange={(messaging) => set({ messaging })} />
				<Section
					title="Pillars"
					help="What you post about, each for an audience and a purpose, with its share of posts: 3 to 5, adding up to 100%."
				>
					<Pillars
						pillars={edited.pillars}
						onChange={(pillars) => set({ pillars })}
						audiences={edited.audiences}
						most={5}
					/>
				</Section>
				<VoiceCard
					voice={edited.voice}
					onChange={(voice) => set({ voice })}
					most={4}
					help="How you sound on your own channels, and on a member's where they left a part empty."
				/>
				<StyleCard
					style={edited.style}
					onChange={(style) => set({ style })}
					help="Checked in every text written for you or your members; a setting made here holds over a member's."
				/>
				<ExamplesCard
					examples={edited.examples}
					onChange={(examples) => set({ examples })}
					pillars={edited.pillars}
					help="Posts done right, and wrong, each saying why: they teach more than any adjective."
				/>
				<GoalsCard
					goals={edited.goals}
					channels={edited.channels}
					onGoals={(goals) => set({ goals })}
					onChannels={(channels) => set({ channels })}
				/>
			</Editing.Provider>
		</Pane>
	);
}

// A member's strategy: the user's own, which they edit (`mine`), drafted as the org's is; or
// another's, to read, whose draft and actions are never reached.
function MemberEditor({
	member,
	saved,
	draft,
	orgPillars,
	mine,
	nameOf,
}: {
	member: Member;
	saved: VersionedMemberStrategy;
	draft: MemberStrategy | null;
	orgPillars: Pillar[];
	mine: boolean;
	nameOf: (userId: string) => string;
}) {
	// Written live in each of the member's own windows (live.ts); read by others as saved.
	const item = mine ? { kind: "member-strategy" as const, id: member.userId } : null;
	const live = useLive(item, (doc) => fillStrategy(doc, draft ?? saved.strategy));
	const drafting = useDrafting({
		published: saved.strategy,
		draft,
		saveDraft: api.saveOwnStrategyDraft,
		discardDraft: api.discardOwnStrategyDraft,
		publish: (strategy: MemberStrategy) => api.saveOwnStrategy(withoutBlankMemberRows(strategy)),
		live,
		schema: MemberStrategySchema,
	});
	const { edited, edit: setEdited } = drafting;
	const [peek, setPeek] = useState<Peek>("none");
	return (
		<Pane>
			<Bar
				drafting={draftingIf(mine, drafting)}
				onPeek={peeksIf(mine, setPeek)}
				setup={setupIf(mine, OWN_SETUP)}
				live={item}
			/>
			<BriefPeek open={peek === "brief"} onClose={() => setPeek("none")} tasks={OWN_TASKS} />
			<History
				open={peek === "history"}
				onClose={() => setPeek("none")}
				load={api.ownStrategyVersions}
				listKey="own"
				nameOf={nameOf}
				onRestore={restoreIf(mine, setEdited)}
				onDelete={deleteIf(mine, api.deleteOwnStrategyVersion)}
			/>
			<Title name={member.name} about={memberAbout(saved.version, mine, drafting.dirty)} />
			<Editing.Provider value={mine}>
				<AboutCard strategy={edited} onChange={setEdited} />
				<PicksCard strategy={edited} onChange={setEdited} orgPillars={orgPillars} />
				<VoiceCard
					voice={edited.voice}
					onChange={(voice) => setEdited({ ...edited, voice })}
					most={3}
					help="How they sound on their own posts and comments; a part left empty takes the org's."
				/>
				<StyleCard
					style={edited.style}
					onChange={(style) => setEdited({ ...edited, style })}
					help="Added to the org's: words avoided join its, and a setting the org made holds over this."
				/>
				<ExamplesCard
					examples={edited.examples}
					onChange={(examples) => setEdited({ ...edited, examples })}
					pillars={[...orgPillars, ...edited.pillars]}
					help="Their best posts and comments, each saying why."
				/>
				<InstructionsCard strategy={edited} onChange={setEdited} />
			</Editing.Provider>
		</Pane>
	);
}

// The tasks a brief is shown for: the org's posts on its strategy; the user's posts, comments
// and replies on their own.
const ORG_TASKS: Task[] = ["org-post"];
const OWN_TASKS: Task[] = ["member-post", "comment", "reply"];

// What "Set up with Xsocial" opens the agent with, for the user to send or add to: the agent then
// reads what the app holds and interviews them a part at a time (assistant.rs, Setup).
const ORG_SETUP = "Let's set up our org's strategy together.";
const OWN_SETUP = "Let's set up my strategy together.";

// The draft to set the strategy up with, where the user can edit it; null elsewhere (the org's
// for a member who is not its admin, another member's).
function setupIf(editing: boolean, draft: string): string | null {
	if (!editing) return null;
	return draft;
}

// Restore, from the history, where the strategy can be edited: loads a version into the form.
function restoreIf<T>(
	editing: boolean,
	load: (strategy: T) => void,
): ((strategy: T) => void) | null {
	if (!editing) return null;
	return load;
}

// Deleting an older version, from the history, where the strategy can be edited: the org's by
// its admins, each member's own by them.
function deleteIf(
	editing: boolean,
	remove: (id: string) => Promise<unknown>,
): ((id: string) => Promise<unknown>) | null {
	if (!editing) return null;
	return remove;
}

// The brief and the history, for the user's own strategy; neither for another member's.
function peeksIf(mine: boolean, open: (peek: Peek) => void): ((peek: Peek) => void) | null {
	if (!mine) return null;
	return open;
}

// Who a user id is, among the org's members: their name; "Someone no longer in the org" for an
// id none has; "A member" while they load.
function namesOf(members: Loaded<Member[]>): (userId: string) => string {
	return (userId) => {
		if (members.state !== "ready") return "A member";
		const found = members.data.find((member) => member.userId === userId);
		if (found === undefined) return "Someone no longer in the org";
		return found.name;
	};
}

// The bar's draft and its actions, where the strategy is edited; none where it is only read.
function draftingIf(editing: boolean, drafting: BarDrafting): BarDrafting | null {
	if (!editing) return null;
	return drafting;
}

// The line under the org's name: what it is, its version, whether what shows is not published
// yet, and why it is read only for a member.
//
// | version | admin | dirty | about                                                          |
// | ------- | ----- | ----- | -------------------------------------------------------------- |
// | 3       | yes   | no    | The org's strategy, above every member's · Version 3          |
// | 3       | yes   | yes   | … · Version 3 · Unpublished changes                            |
// | none    | yes   | yes   | … · Not published yet · Unpublished changes                    |
// | 3       | no    | no    | … · Version 3 · Its admins edit it                             |
function orgAbout(version: Version | null, admin: boolean, dirty: boolean): string {
	const parts = ["The org's strategy, above every member's", versionText(version)];
	if (dirty) parts.push("Unpublished changes");
	if (!admin) parts.push("Its admins edit it");
	return parts.join(" · ");
}

// The line under a member's email: whose it is, its version, whether what shows is not
// published yet, and that only they edit it.
//
// | mine | dirty | about                                                       |
// | ---- | ----- | ----------------------------------------------------------- |
// | yes  | no    | Yours, on top of the org's · Version 2                      |
// | yes  | yes   | Yours, on top of the org's · Version 2 · Unpublished changes |
// | no   | no    | Theirs, on top of the org's · Version 2 · Only they edit it |
function memberAbout(version: Version | null, mine: boolean, dirty: boolean): string {
	if (!mine) {
		return ["Theirs, on top of the org's", versionText(version), "Only they edit it"].join(" · ");
	}
	const parts = ["Yours, on top of the org's", versionText(version)];
	if (dirty) parts.push("Unpublished changes");
	return parts.join(" · ");
}

function versionText(version: Version | null): string {
	if (version === null) return "Not published yet";
	return `Version ${version.number}`;
}

// The open strategy's name, and what it is under it.
function Title({ name, about }: { name: string; about: string }) {
	return (
		<header className="flex flex-col gap-1">
			<h2 dir="auto" className="text-heading-md text-ink">
				{name}
			</h2>
			<p className="text-body-sm text-mute">{about}</p>
		</header>
	);
}

// The right pane: scrolling on its own, the strategy in a column down its middle.
function Pane({ children }: { children: ReactNode }) {
	return (
		<div className="min-w-0 flex-1 overflow-y-auto">
			<article className="mx-auto flex max-w-3xl flex-col gap-8 px-10 py-8">{children}</article>
		</div>
	);
}

// The right pane's shape while a strategy loads.
function PaneLoading() {
	return (
		<Pane>
			<span className="sr-only">Loading the strategy</span>
			<Skeleton className="h-7 w-48" />
			<Skeleton className="h-32 w-full" />
			<Skeleton className="h-32 w-full" />
		</Pane>
	);
}

// The page's shape while the account loads.
function Loading() {
	return (
		<div className="flex h-full">
			<span className="sr-only">Loading the strategies</span>
			<div className="w-80 shrink-0 border-hairline border-e">
				<RowsLoading />
			</div>
			<PaneLoading />
		</div>
	);
}
