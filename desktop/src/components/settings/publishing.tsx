import { safe } from "@xsocial/common";
import { Avatar, Button, Skeleton, Switch } from "@xsocial/ui";
import { useEffect, useState } from "react";

import { api, type Linkedin, type Status } from "@/api";
import { connectionName } from "@/components/common/connection";
import { Unavailable } from "@/components/common/unavailable";
import { Block, Group, Row } from "@/components/settings/card";
import { DailyLimit } from "@/components/settings/limit";
import { PaceLine } from "@/components/settings/pace";
import { Secret } from "@/components/settings/secret";
import { plural } from "@/format";
import type { Loaded } from "@/hooks/command";
import { useSaved } from "@/hooks/optimistic/saved";
import { toast } from "@/toasts";

/**
 * Publishing approved comments on LinkedIn through Publora, in two groups. Publora: in the dev
 * build, whether a mocked Publora answers instead; the API key, then which connected LinkedIn
 * account comments; until both are set, approved comments wait in the queue. Scheduling: how
 * LinkedIn's limits pace the account, only after one (PaceLine, pace.tsx); whether it schedules
 * at all (off, the user engages by hand), and only while it does, the
 * reactions and reposts the app may make on its own, each with its own switch, and last the
 * most of one person's posts and comments engaged with a day. Every switch, and the account
 * chosen, is optimistic (saved.ts): it shows at once, and holds until the status loads again;
 * turning scheduling off hides the rows that need it at once too. The API key is a secret,
 * only ever shown as the app's hint of it, so it shows once the app has saved it.
 *
 *   Publora
 *   Approved comments are posted through Publora, one at a time, …
 *   ┌──────────────────────────────────────────────────────────────┐
 *   │ API key                                                       │
 *   │ [sk_publora_4b…5m                                    ] (Edit) │
 *   ├──────────────────────────────────────────────────────────────┤
 *   │ LinkedIn account                                              │
 *   │ (JD) Jane Doe                           Comments as this account│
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
	onChanged,
}: {
	status: Status;
	/** Loads the status again, settling once it has. */
	onChanged: () => Promise<void>;
}) {
	const [scheduling, schedule] = useSaved({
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
				<Block label="API key" help="On app.publora.com, under Settings, then API.">
					<Secret
						label="Publora API key"
						hint={status.publoraKeyHint}
						placeholder="sk_publora_4bWnbAWuXzYqZfC1aBcD2eFgH3iJkL5m"
						save={api.setPubloraKey}
						onSaved={onChanged}
					/>
				</Block>
				<AccountsBlock status={status} onChanged={onChanged} />
				<Queue status={status} />
			</Group>
			<Group title="Scheduling">
				<PaceLine pace={status.pace} />
				<Auto
					title="Schedule through Publora"
					help="The reactions, reposts and comments you schedule go out on LinkedIn through Publora, paced in the queue. Turn this off to react, repost and comment on LinkedIn yourself: nothing can be scheduled, and the queue pauses until you turn it back on."
					enabled={scheduling}
					onChange={schedule}
				/>
				<OnItsOwn status={status} scheduling={scheduling} onChanged={onChanged} />
				<DailyLimit status={status} scheduling={scheduling} onChanged={onChanged} />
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
 * The LinkedIn account that comments, to choose among those on the Publora account: once a key
 * is saved, or the mocked Publora is on.
 */
function AccountsBlock({ status, onChanged }: Saving) {
	if (publoraSource(status) === null) return null;
	return (
		<Block label="LinkedIn account" help="The account that comments, among those on Publora.">
			<Accounts status={status} onChanged={onChanged} />
		</Block>
	);
}

/**
 * The reactions and reposts the app may make on its own, through the queue; only while it
 * schedules (`scheduling`, as its switch shows it), as nothing goes out through Publora otherwise.
 */
function OnItsOwn({ status, scheduling, onChanged }: Saving & { scheduling: boolean }) {
	const [autoReact, react] = useSaved({
		saved: status.autoReact,
		save: api.setAutoReact,
		reload: onChanged,
	});
	const [autoRepost, repost] = useSaved({
		saved: status.autoRepost,
		save: api.setAutoRepost,
		reload: onChanged,
	});

	if (!scheduling) return null;
	return (
		<>
			<Auto
				title="React on its own"
				help="Every post gets a reaction. With this on, the one Xsocial suggests is scheduled as soon as it suggests it, without waiting for you; a suggested comment still waits for you. Turning this off stops scheduling new ones; those scheduled already still go out, unless you cancel them in Schedules."
				enabled={autoReact}
				onChange={react}
			/>
			<Auto
				title="Repost on its own"
				help="When Xsocial suggests reposting a post, the repost is scheduled at once, without waiting for you. Turning this off stops scheduling new ones; those scheduled already still go out, unless you cancel them in Schedules."
				enabled={autoRepost}
				onChange={repost}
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
	const [mock, change] = useSaved({ saved, save: api.setMockPublora, reload: onChanged });
	return (
		<Auto
			title="Use a mocked Publora"
			help="For developing: the local API answers in Publora's place, with pretend channels and LinkedIn accounts, and what you schedule is recorded as done without reaching Publora or LinkedIn. Switching forgets the LinkedIn account you chose."
			enabled={mock}
			onChange={change}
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
 * The LinkedIn accounts on the Publora account, to choose the one that comments. Shown once a
 * key is saved, or the mocked Publora is on (AccountsBlock). Choosing one shows it chosen at once.
 */
function Accounts({ status, onChanged }: Saving) {
	const [platform, choose] = useSaved({
		saved: status.publoraPlatform,
		save: savePlatform,
		reload: onChanged,
	});
	const source = publoraSource(status);
	const accounts = useAccounts(source);
	if (source === null) return null;
	if (accounts.state === "loading")
		return <Skeleton className="h-12 w-full" label="Loading accounts" />;
	if (accounts.state === "failed") return <Unavailable what="your LinkedIn accounts on Publora" />;
	if (accounts.data.length === 0) {
		return (
			<p className="text-body-sm text-mute">
				No LinkedIn account is connected to Publora yet: connect one on app.publora.com.
			</p>
		);
	}
	return (
		<ul className="divide-y divide-hairline-soft rounded-sm border border-hairline">
			{accounts.data.map((account) => (
				<Account
					key={account.platformId}
					account={account}
					chosen={account.platformId === platform}
					onChoose={() => choose(account.platformId)}
				/>
			))}
		</ul>
	);
}

/**
 * Saves the account that comments, by its platform id. Accounts only ever chooses one, so there
 * is no asking for none (`null`, the status's before any is chosen).
 */
function savePlatform(platformId: string | null): Promise<unknown> {
	if (platformId === null) return Promise.resolve(null);
	return api.setPubloraPlatform(platformId);
}

/**
 * Which Publora the accounts come from: the mocked one while it is on, else the one of the saved
 * key (its hint stands for it); null with neither.
 *
 * | mockPublora | publoraKeyHint | source       |
 * | ----------- | -------------- | ------------ |
 * | true        | any            | "mock"       |
 * | false, null | "sk_…4bWn"     | "sk_…4bWn"   |
 * | false, null | null           | null         |
 */
function publoraSource(status: Status): string | null {
	if (status.mockPublora === true) return "mock";
	return status.publoraKeyHint;
}

/**
 * Loads the accounts once per source, not on every change the app announces: each load asks
 * Publora over the network.
 */
function useAccounts(source: string | null): Loaded<Linkedin[]> {
	const [loaded, setLoaded] = useState<{ source: string; accounts: Loaded<Linkedin[]> } | null>(
		null,
	);

	/**
	 * Asks for the source's accounts as it changes; an answer that comes after the source changed
	 * again (`current` false) is dropped, so it never shows under another key.
	 */
	useEffect(() => {
		if (source === null) return;
		let current = true;
		loadAccounts().then((accounts) => {
			if (current) setLoaded({ source, accounts });
		});
		return () => {
			current = false;
		};
	}, [source]);

	/** Loading until this source's answer comes, whatever the last source's said. */
	if (loaded === null || loaded.source !== source) return { state: "loading" };
	return loaded.accounts;
}

/** Asks Publora for the accounts; a failure (a wrong key, no network) is raised as a toast. */
async function loadAccounts(): Promise<Loaded<Linkedin[]>> {
	const result = await safe(api.publoraConnections);
	const error = result.error();
	if (!error) return { state: "ready", data: result.unwrap() };
	toast(error.message);
	return { state: "failed", error: error.message };
}

/**
 * A LinkedIn account as a line of the list: its picture and name, a note when it must be
 * reconnected, and choosing it on the right.
 *
 *   (JD) Jane Doe                                    Comments as this account
 */
function Account({
	account,
	chosen,
	onChoose,
}: {
	account: Linkedin;
	/** Whether it is the one that comments, as shown. */
	chosen: boolean;
	/** Makes it the one that comments. */
	onChoose: () => void;
}) {
	const name = connectionName(account);
	return (
		<li className="flex items-center gap-3 px-3 py-2">
			<Avatar label={name} url={account.profileImageUrl} size="md" />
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

/** A note under an account Publora lost access to, to reconnect it; nothing otherwise. */
function Reconnect({ account }: { account: Linkedin }) {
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
	const comments = plural(status.queued, "approved comment", "approved comments");
	if (status.publoraKeyHint === null || status.publoraPlatform === null) {
		return (
			<Block>
				<p className="text-body-sm text-warning-deep">
					{comments} will wait until an account is chosen.
				</p>
			</Block>
		);
	}
	return (
		<Block>
			<p className="text-body-sm text-mute">{comments} queued to publish.</p>
		</Block>
	);
}
