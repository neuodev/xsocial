import type { UserId } from "@xsocial/common";
import { Avatar, Button, Skeleton, Switch } from "@xsocial/ui";

import { api, type PubloraAccount, type Status } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Block, Group, Row } from "@/components/settings/card";
import { DailyLimit } from "@/components/settings/limit";
import { PaceLine } from "@/components/settings/pace";
import { plural } from "@/format";
import { useCommand } from "@/hooks/command";
import { useSaved } from "@/hooks/optimistic/saved";

/**
 * Publishing approved comments on LinkedIn through Publora, in two groups. Publora: in the dev
 * build, whether a mocked Publora answers instead; where the org's keys are (Settings →
 * Publora, publora.tsx); then the user's identity, the LinkedIn account they engage as, among
 * the org's accounts free or theirs, from every key; until it is chosen, approved comments wait
 * in the queue. Scheduling: how LinkedIn's limits pace the account, only after one (PaceLine,
 * pace.tsx); whether it schedules at all (off, the user engages by hand), and only while it
 * does, the reactions and reposts the app may make on its own, each with its own switch, and last
 * the most of one person's posts and comments engaged with a day. Every switch, and the account
 * chosen, is optimistic (saved.ts): it shows at once, and holds until the status loads again;
 * turning scheduling off hides the rows that need it at once too.
 *
 *   Publora
 *   Approved comments are posted through Publora, one at a time, …
 *   ┌──────────────────────────────────────────────────────────────┐
 *   │ Keys                              In Settings → Publora        │
 *   ├──────────────────────────────────────────────────────────────┤
 *   │ Your LinkedIn account                                         │
 *   │ (JD) Jane Doe                           Comments as this account│
 *   │ (TR) Tom Reed                                            (Use)  │
 *   └──────────────────────────────────────────────────────────────┘
 *   Scheduling
 *   ┌──────────────────────────────────────────────────────────────┐
 *   │ LinkedIn is limiting your account: nothing goes out until …   │
 *   ├──────────────────────────────────────────────────────────────┤
 *   │ Schedule through Publora                                 [ ●] │
 *   │ React on its own                                         [● ] │
 *   │ Limit per person a day                                   [ ●] │
 *   └──────────────────────────────────────────────────────────────┘
 */
export function Publishing({
	status,
	userId,
	onChanged,
}: {
	status: Status;
	/** The signed-in user, whose own accounts they may choose; null while out of reach. */
	userId: UserId | null;
	/** Loads the status again, settling once it has. */
	onChanged: () => Promise<void>;
}) {
	const [schedulingOn, saveScheduling] = useSaved({
		saved: status.scheduling,
		save: api.setScheduling,
		reload: onChanged,
	});
	return (
		<>
			<Group
				title="Publora"
				help="Approved comments are posted through Publora, one at a time, 10 to 20 minutes apart, at any hour; Post now posts at once. When LinkedIn limits your account, Xsocial pauses it, spaces the rest further apart and moves your queue to match, then eases back on its own."
			>
				<Mock status={status} onChanged={onChanged} />
				<Row
					label="Keys"
					help="The org's Publora keys, and the accounts they reach, are in Settings → Publora."
				/>
				<IdentityBlock status={status} userId={userId} onChanged={onChanged} />
				<Queue status={status} />
			</Group>
			<Group title="Scheduling">
				<PaceLine pace={status.pace} />
				<Auto
					title="Schedule through Publora"
					help="The reactions, reposts and comments you schedule go out on LinkedIn through Publora, paced in the queue. Turn this off to react, repost and comment on LinkedIn yourself: nothing can be scheduled, and the queue pauses until you turn it back on."
					enabled={schedulingOn}
					onChange={saveScheduling}
				/>
				<OnItsOwn status={status} schedulingOn={schedulingOn} onChanged={onChanged} />
				<DailyLimit status={status} scheduling={schedulingOn} onChanged={onChanged} />
			</Group>
		</>
	);
}

/** What the rows that save a setting of the status take: the status, and its reload to await. */
type Saving = {
	/** The status, as last loaded. */
	status: Status;
	/** Loads the status again, settling once it has. */
	onChanged: () => Promise<void>;
};

/**
 * The user's identity, to choose among the org's LinkedIn accounts (docs/publora.md, §4): once
 * the org publishes through a key, or the mocked Publora is on.
 */
function IdentityBlock({ status, userId, onChanged }: Saving & { userId: UserId | null }) {
	if (!canPublish(status)) return null;
	return (
		<Block
			label="Your LinkedIn account"
			help="The account your engagements go out as: one of the org's, through any key reaching it, free or already yours. Choosing it makes it yours."
		>
			<Identity status={status} userId={userId} onChanged={onChanged} />
		</Block>
	);
}

/**
 * The reactions and reposts the app may make on its own, through the queue; only while it
 * schedules (`schedulingOn`, as its switch shows it), as nothing goes out through Publora
 * otherwise.
 */
function OnItsOwn({ status, schedulingOn, onChanged }: Saving & { schedulingOn: boolean }) {
	const [autoReactOn, saveAutoReact] = useSaved({
		saved: status.autoReact,
		save: api.setAutoReact,
		reload: onChanged,
	});
	const [autoRepostOn, saveAutoRepost] = useSaved({
		saved: status.autoRepost,
		save: api.setAutoRepost,
		reload: onChanged,
	});

	if (!schedulingOn) return null;
	return (
		<>
			<Auto
				title="React on its own"
				help="Every post gets a reaction. With this on, the one Xsocial suggests is scheduled as soon as it suggests it, without waiting for you; a suggested comment still waits for you. Turning this off stops scheduling new ones; those scheduled already still go out, unless you cancel them in Schedules."
				enabled={autoReactOn}
				onChange={saveAutoReact}
			/>
			<Auto
				title="Repost on its own"
				help="When Xsocial suggests reposting a post, the repost is scheduled at once, without waiting for you. Turning this off stops scheduling new ones; those scheduled already still go out, unless you cancel them in Schedules."
				enabled={autoRepostOn}
				onChange={saveAutoRepost}
			/>
		</>
	);
}

/**
 * The mocked Publora's switch, in the dev build only (the status says null elsewhere): on, the
 * local API answers in Publora's place, for developing without a key or touching LinkedIn.
 */
function Mock({ status, onChanged }: Saving) {
	if (status.mockPublora === null) return null;
	return <MockSwitch saved={status.mockPublora} onChanged={onChanged} />;
}

/** The mocked Publora's switch itself, once the status says it can be on: it turns at once. */
function MockSwitch({
	saved,
	onChanged,
}: {
	/** Whether the mocked Publora is on, as the app has it saved. */
	saved: boolean;
	/** Loads the status again, settling once it has. */
	onChanged: () => Promise<void>;
}) {
	const [mockOn, saveMock] = useSaved({ saved, save: api.setMockPublora, reload: onChanged });
	return (
		<Auto
			title="Use a mocked Publora"
			help="For developing: the local API answers in Publora's place, with pretend channels and LinkedIn accounts, and what you schedule is recorded as done without reaching Publora or LinkedIn. Switching forgets the LinkedIn account you chose."
			enabled={mockOn}
			onChange={saveMock}
		/>
	);
}

/**
 * One action the app may take on its own, as a row with what it does and its switch on the
 * right: applies at once, to the posts written for from then on. Comments always wait for the
 * user's approval.
 */
function Auto({
	title,
	help,
	enabled,
	onChange,
}: {
	/** The row's name, and its switch's label: "React on its own". */
	title: string;
	/** What it does, under its name. */
	help: string;
	/** Whether it is on, as shown. */
	enabled: boolean;
	/** Turns it on or off. */
	onChange: (enabled: boolean) => void;
}) {
	return (
		<Row label={title} help={help}>
			<Switch checked={enabled} onChange={onChange} label={title} />
		</Row>
	);
}

/**
 * The org's LinkedIn accounts the user may choose as their identity, free or already theirs,
 * read from the API (every key's, synced at most every 10 minutes). Choosing one shows it chosen
 * at once; the API makes it theirs, and a refusal toasts.
 */
function Identity({ status, userId, onChanged }: Saving & { userId: UserId | null }) {
	const [chosenPlatformId, choosePlatformId] = useSaved({
		saved: status.publoraPlatform,
		save: saveIdentity,
		reload: onChanged,
	});
	const [linkedinAccounts] = useCommand(listLinkedinAccounts, "", { topics: ["settings"] });
	if (linkedinAccounts.state === "loading") {
		return <Skeleton className="h-12 w-full" label="Loading the org's LinkedIn accounts" />;
	}
	if (linkedinAccounts.state === "failed") {
		return <Unavailable what="the org's LinkedIn accounts" />;
	}
	const choosable = choosableAccounts(linkedinAccounts.data, userId);
	if (choosable.length === 0) {
		return (
			<p className="text-body-sm text-mute">
				No LinkedIn account of the org's is free: connect yours on app.publora.com, and have an
				admin add its key in Settings → Publora.
			</p>
		);
	}
	return (
		<ul className="divide-y divide-hairline-soft rounded-sm border border-hairline">
			{choosable.map((account) => (
				<IdentityOption
					key={account.id}
					account={account}
					chosen={account.platformId === chosenPlatformId}
					onChoose={() => choosePlatformId(account.platformId)}
				/>
			))}
		</ul>
	);
}

/** The org's LinkedIn accounts, from every key. */
function listLinkedinAccounts(): Promise<PubloraAccount[]> {
	return api.publoraAccounts({ platform: "linkedin" });
}

/**
 * The accounts among `accounts` the user `userId` may choose as their identity: those nobody owns
 * and their own; none while the user is unknown.
 *
 *   Jane (nobody's), Tom (Omar's), Mo (the user's), Acme (the org's) → Jane, Mo
 */
export function choosableAccounts(
	accounts: PubloraAccount[],
	userId: UserId | null,
): PubloraAccount[] {
	if (userId === null) return [];
	return accounts.filter(
		(account) =>
			account.owner === null ||
			(account.owner.kind === "member" && account.owner.memberId === userId),
	);
}

/**
 * Saves the user's identity, by its Publora id. Identity only ever chooses one, so there is no
 * asking for none (`null`, the status's before any is chosen).
 */
function saveIdentity(platformId: string | null): Promise<unknown> {
	if (platformId === null) return Promise.resolve(null);
	return api.setPubloraPlatform(platformId);
}

/**
 * Whether the org can publish: it mocks Publora, or a key publishes (its hint stands for it).
 *
 * | mockPublora | publoraKeyHint | can publish |
 * | ----------- | -------------- | ----------- |
 * | true        | any            | yes         |
 * | false, null | "sk_…4bWn"     | yes         |
 * | false, null | null           | no          |
 */
function canPublish(status: Status): boolean {
	return status.mockPublora === true || status.publoraKeyHint !== null;
}

/**
 * An account as a line of the list: its picture and name, a note when it must be reconnected,
 * and choosing it on the right.
 *
 *   (JD) Jane Doe                                    Comments as this account
 */
function IdentityOption({
	account,
	chosen,
	onChoose,
}: {
	account: PubloraAccount;
	/** Whether it is the user's identity, as shown. */
	chosen: boolean;
	/** Makes it the user's identity. */
	onChoose: () => void;
}) {
	const name = accountName(account);
	return (
		<li className="flex items-center gap-3 px-3 py-2">
			<Avatar label={name} url={account.pictureUrl} size="md" />
			<div className="min-w-0 flex-1">
				<p className="truncate text-label-sm text-ink">
					<bdi>{name}</bdi>
				</p>
				<Reconnect account={account} />
			</div>
			<Choose chosen={chosen} onChoose={onChoose} />
		</li>
	);
}

/** An account by the name Publora gave it, else its handle, else Publora's id. */
function accountName(account: PubloraAccount): string {
	if (account.name !== null) return account.name;
	if (account.username !== null) return account.username;
	return account.platformId;
}

/** A note under an account Publora lost access to, to reconnect it; nothing otherwise. */
function Reconnect({ account }: { account: PubloraAccount }) {
	if (account.connectionStatus !== "reconnect_required") return null;
	return (
		<p className="text-body-sm text-warning-deep">Reconnect it on app.publora.com to comment.</p>
	);
}

/** "Comments as this account" on the one chosen; Use on the others. */
function Choose({ chosen, onChoose }: { chosen: boolean; onChoose: () => void }) {
	if (chosen) return <span className="text-body-sm text-link">Comments as this account</span>;
	return (
		<Button variant="ghost" onClick={onChoose}>
			Use
		</Button>
	);
}

/**
 * What happens to the approved comments now, in a line of the group: waiting for the setup, or
 * on their way; nothing while none waits.
 *
 *   2 approved comments will wait until an account is chosen.
 *   2 approved comments queued to publish.
 */
function Queue({ status }: { status: Status }) {
	if (status.queued === 0) return null;
	const approvedComments = plural(status.queued, "approved comment", "approved comments");
	if (!canPublish(status) || status.publoraPlatform === null) {
		return (
			<Block>
				<p className="text-body-sm text-warning-deep">
					{approvedComments} will wait until an account is chosen.
				</p>
			</Block>
		);
	}
	return (
		<Block>
			<p className="text-body-sm text-mute">{approvedComments} queued to publish.</p>
		</Block>
	);
}
