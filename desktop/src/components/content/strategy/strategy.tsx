import type {
	MemberStrategy,
	Pillar,
	Strategy,
	Task,
	Version,
	VersionedMemberStrategy,
	VersionedStrategy,
} from "@xsocial/common";
import { Avatar, Button, IconButton, Skeleton } from "@xsocial/ui";
import { Building2, HistoryIcon, ScrollText } from "lucide-react";
import { type ReactNode, useState } from "react";

import { type AccountStanding, api, attempt, type Member, type Org } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { AboutCard, InstructionsCard, PicksCard } from "@/components/content/strategy/about";
import { BriefPeek } from "@/components/content/strategy/brief";
import { ExamplesCard } from "@/components/content/strategy/examples";
import { Editing, Section } from "@/components/content/strategy/fields";
import { changed } from "@/components/content/strategy/form";
import { GoalsCard } from "@/components/content/strategy/goals";
import { History } from "@/components/content/strategy/history";
import { MessagingCard } from "@/components/content/strategy/messaging";
import { Pillars } from "@/components/content/strategy/pillars";
import { AudiencesCard, PositioningCard } from "@/components/content/strategy/positioning";
import { StyleCard } from "@/components/content/strategy/style";
import { VoiceCard } from "@/components/content/strategy/voice";
import { BarActions } from "@/components/frame";
import { ROLE_LABELS } from "@/components/org/members";
import { current } from "@/components/org/org";
import { type Loaded, useCommand } from "@/hooks/command";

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
	const [account] = useCommand(api.account, "", { quiet: true });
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
	const [members] = useCommand(() => api.orgMembers(org.id), org.id);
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
				<Avatar label={member.email} url={null} size="sm" />
				<span className="min-w-0 flex-1 truncate text-ink">{member.email}</span>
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

// The org's strategy, editable for an admin.
function OrgOpened({ org, nameOf }: { org: Org; nameOf: (userId: string) => string }) {
	const [loaded] = useCommand(api.strategy);
	if (loaded.state === "loading") return <PaneLoading />;
	if (loaded.state === "failed")
		return (
			<Pane>
				<Unavailable what="the org's strategy" />
			</Pane>
		);
	return (
		<OrgEditor
			key={versionKey(loaded.data.version)}
			org={org}
			saved={loaded.data}
			admin={org.role === "admin"}
			nameOf={nameOf}
		/>
	);
}

// The user's own strategy, theirs to edit, with the org's pillars to pick from.
function OwnOpened({ member, nameOf }: { member: Member; nameOf: (userId: string) => string }) {
	const [loaded] = useCommand(api.ownStrategy);
	const [org] = useCommand(api.strategy);
	if (loaded.state === "loading") return <PaneLoading />;
	if (loaded.state === "failed")
		return (
			<Pane>
				<Unavailable what="your strategy" />
			</Pane>
		);
	return (
		<MemberEditor
			key={versionKey(loaded.data.version)}
			member={member}
			saved={loaded.data}
			orgPillars={pillarsOf(org)}
			mine
			nameOf={nameOf}
		/>
	);
}

// Another member's strategy, to read: only they save it.
function TheirsOpened({ member, nameOf }: { member: Member; nameOf: (userId: string) => string }) {
	const [loaded] = useCommand(() => api.memberStrategy(member.userId), member.userId);
	const [org] = useCommand(api.strategy);
	if (loaded.state === "loading") return <PaneLoading />;
	if (loaded.state === "failed")
		return (
			<Pane>
				<Unavailable what="their strategy" />
			</Pane>
		);
	return (
		<MemberEditor
			key={`${member.userId}:${versionKey(loaded.data.version)}`}
			member={member}
			saved={loaded.data}
			orgPillars={pillarsOf(org)}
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
	admin,
	nameOf,
}: {
	org: Org;
	saved: VersionedStrategy;
	admin: boolean;
	nameOf: (userId: string) => string;
}) {
	const [edited, setEdited] = useState<Strategy>(saved.strategy);
	const [peek, setPeek] = useState<Peek>("none");
	const set = (part: Partial<Strategy>) => setEdited({ ...edited, ...part });
	return (
		<Pane>
			<Bar
				dirty={admin && changed(saved.strategy, edited)}
				onSave={() => api.saveStrategy(edited)}
				onPeek={setPeek}
			/>
			<BriefPeek open={peek === "brief"} onClose={() => setPeek("none")} tasks={ORG_TASKS} />
			<History
				open={peek === "history"}
				onClose={() => setPeek("none")}
				load={api.strategyVersions}
				listKey="org"
				nameOf={nameOf}
				onRestore={restoreIf(admin, setEdited)}
			/>
			<Title name={org.name} about={orgAbout(saved.version, admin)} />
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

function MemberEditor({
	member,
	saved,
	orgPillars,
	mine,
	nameOf,
}: {
	member: Member;
	saved: VersionedMemberStrategy;
	orgPillars: Pillar[];
	mine: boolean;
	nameOf: (userId: string) => string;
}) {
	const [edited, setEdited] = useState<MemberStrategy>(saved.strategy);
	const [peek, setPeek] = useState<Peek>("none");
	return (
		<Pane>
			<Bar
				dirty={mine && changed(saved.strategy, edited)}
				onSave={() => api.saveOwnStrategy(edited)}
				onPeek={peeksIf(mine, setPeek)}
			/>
			<BriefPeek open={peek === "brief"} onClose={() => setPeek("none")} tasks={OWN_TASKS} />
			<History
				open={peek === "history"}
				onClose={() => setPeek("none")}
				load={api.ownStrategyVersions}
				listKey="own"
				nameOf={nameOf}
				onRestore={restoreIf(mine, setEdited)}
			/>
			<Title name={member.email} about={memberAbout(saved.version, mine)} />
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

// Restore, from the history, where the strategy can be edited: loads a version into the form.
function restoreIf<T>(
	editing: boolean,
	load: (strategy: T) => void,
): ((strategy: T) => void) | null {
	if (!editing) return null;
	return load;
}

// The brief and the history, for the user's own strategy; neither for another member's.
function peeksIf(mine: boolean, open: (peek: Peek) => void): ((peek: Peek) => void) | null {
	if (!mine) return null;
	return open;
}

// Who a user id is, among the org's members: their email; "Someone no longer in the org" for an
// id none has, or while they load.
function namesOf(members: Loaded<Member[]>): (userId: string) => string {
	return (userId) => {
		if (members.state !== "ready") return "A member";
		const found = members.data.find((member) => member.userId === userId);
		if (found === undefined) return "Someone no longer in the org";
		return found.email;
	};
}

// The line under the org's name: what it is, its version, and why it is read only for a member.
//
// | version | admin | about                                                        |
// | ------- | ----- | ------------------------------------------------------------ |
// | 3       | yes   | The org's strategy, above every member's · Version 3        |
// | none    | yes   | The org's strategy, above every member's · Not saved yet    |
// | 3       | no    | … · Version 3 · Its admins edit it                           |
function orgAbout(version: Version | null, admin: boolean): string {
	const parts = ["The org's strategy, above every member's", versionText(version)];
	if (!admin) parts.push("Its admins edit it");
	return parts.join(" · ");
}

// The line under a member's email: whose it is, its version, and that only they edit it.
//
// | mine | about                                                   |
// | ---- | ------------------------------------------------------- |
// | yes  | Yours, on top of the org's · Version 2                  |
// | no   | Theirs, on top of the org's · Version 2 · Only they edit it |
function memberAbout(version: Version | null, mine: boolean): string {
	if (mine) return ["Yours, on top of the org's", versionText(version)].join(" · ");
	return ["Theirs, on top of the org's", versionText(version), "Only they edit it"].join(" · ");
}

function versionText(version: Version | null): string {
	if (version === null) return "Not saved yet";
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

// Which side peek is open over the pane: none, the brief, or the history.
type Peek = "none" | "brief" | "history";

// The bar: the brief and the history, as icons, where the strategy has them (another member's
// has neither: the brief is the user's, and only its member pages its history); then Save, while
// something changed.
//
//   📜 🕘 (Save)
function Bar({
	dirty,
	onSave,
	onPeek,
}: {
	dirty: boolean;
	onSave: () => Promise<unknown>;
	onPeek: ((peek: Peek) => void) | null;
}) {
	return (
		<BarActions>
			<Peeks onPeek={onPeek} />
			<Save dirty={dirty} onSave={onSave} />
		</BarActions>
	);
}

function Peeks({ onPeek }: { onPeek: ((peek: Peek) => void) | null }) {
	if (onPeek === null) return null;
	return (
		<span className="flex items-center gap-1">
			<IconButton
				label="See the brief"
				hint="What a writer reads for a post or a comment"
				icon={<ScrollText aria-hidden="true" />}
				onClick={() => onPeek("brief")}
			/>
			<IconButton
				label="History"
				hint="Every saved version"
				icon={<HistoryIcon aria-hidden="true" />}
				onClick={() => onPeek("history")}
			/>
		</span>
	);
}

// Save, while something changed, busy as it saves.
function Save({ dirty, onSave }: { dirty: boolean; onSave: () => Promise<unknown> }) {
	const [saving, setSaving] = useState(false);
	if (!dirty) return null;
	return (
		<Button
			variant="primary"
			busy={saving}
			onClick={async () => {
				setSaving(true);
				await attempt(onSave);
				setSaving(false);
			}}
		>
			Save
		</Button>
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
