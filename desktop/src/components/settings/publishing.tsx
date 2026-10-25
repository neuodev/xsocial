import { safeAsync } from "@xsocial/common";
import { Avatar, Button, Skeleton, Switch } from "@xsocial/ui";
import { useEffect, useState } from "react";

import { api, attempt, type Linkedin, type Status } from "@/api";
import { connectionName } from "@/components/common/connection";
import { Unavailable } from "@/components/common/unavailable";
import { Block, Group, Row } from "@/components/settings/card";
import { DailyLimit } from "@/components/settings/limit";
import { PaceLine } from "@/components/settings/pace";
import { Secret } from "@/components/settings/secret";
import { plural } from "@/format";
import type { Loaded } from "@/hooks/command";
import { toast } from "@/toasts";

// Publishing approved comments on LinkedIn through Publora, in two groups. Publora: in the dev
// build, whether a mocked Publora answers instead; the API key, then which connected LinkedIn
// account comments; until both are set, approved comments wait in the queue. Scheduling: how
// LinkedIn's limits pace the account, only after one (PaceLine, pace.tsx); whether it schedules
// at all (off, the user engages by hand), and only while it does, the
// reactions and reposts the app may make on its own, each with its own switch, and last the
// most of one person's posts and comments engaged with a day.
//
//   Publora
//   Approved comments are posted through Publora, one at a time, …
//   ┌──────────────────────────────────────────────────────────────┐
//   │ API key                                                       │
//   │ [sk_publora_4b…5m                                    ] (Edit) │
//   ├──────────────────────────────────────────────────────────────┤
//   │ LinkedIn account                                              │
//   │ (JD) Jane Doe                           Comments as this account│
//   └──────────────────────────────────────────────────────────────┘
//   Scheduling
//   ┌──────────────────────────────────────────────────────────────┐
//   │ LinkedIn is limiting your account: nothing goes out until …   │
//   ├──────────────────────────────────────────────────────────────┤
//   │ Schedule through Publora                                 [ ●] │
//   │ React on its own                                         [● ] │
//   │ Limit per person a day                                   [ ●] │
//   └──────────────────────────────────────────────────────────────┘
export function Publishing({ status, onChanged }: { status: Status; onChanged: () => void }) {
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
					enabled={status.scheduling}
					change={api.setScheduling}
					onChanged={onChanged}
				/>
				<OnItsOwn status={status} onChanged={onChanged} />
				<DailyLimit status={status} onChanged={onChanged} />
			</Group>
		</>
	);
}

// The LinkedIn account that comments, to choose among those on the Publora account: once a key
// is saved, or the mocked Publora is on.
function AccountsBlock({ status, onChanged }: { status: Status; onChanged: () => void }) {
	if (publoraSource(status) === null) return null;
	return (
		<Block label="LinkedIn account" help="The account that comments, among those on Publora.">
			<Accounts status={status} onChanged={onChanged} />
		</Block>
	);
}

// The reactions and reposts the app may make on its own, through the queue; only while it
// schedules, as nothing goes out through Publora otherwise.
function OnItsOwn({ status, onChanged }: { status: Status; onChanged: () => void }) {
	if (!status.scheduling) return null;
	return (
		<>
			<Auto
				title="React on its own"
				help="Every post gets a reaction. With this on, the one Xsocial suggests is scheduled as soon as it suggests it, without waiting for you; a suggested comment still waits for you. Turning this off stops scheduling new ones; those scheduled already still go out, unless you cancel them in Schedules."
				enabled={status.autoReact}
				change={api.setAutoReact}
				onChanged={onChanged}
			/>
			<Auto
				title="Repost on its own"
				help="When Xsocial suggests reposting a post, the repost is scheduled at once, without waiting for you. Turning this off stops scheduling new ones; those scheduled already still go out, unless you cancel them in Schedules."
				enabled={status.autoRepost}
				change={api.setAutoRepost}
				onChanged={onChanged}
			/>
		</>
	);
}

// The mocked Publora's switch, in the dev build only (the status says null elsewhere): on, the
// local API answers in Publora's place, for developing without a key or touching LinkedIn.
function Mock({ status, onChanged }: { status: Status; onChanged: () => void }) {
	if (status.mockPublora === null) return null;
	return (
		<Auto
			title="Use a mocked Publora"
			help="For developing: the local API answers in Publora's place, with pretend channels and LinkedIn accounts, and what you schedule is recorded as done without reaching Publora or LinkedIn. Switching forgets the LinkedIn account you chose."
			enabled={status.mockPublora}
			change={api.setMockPublora}
			onChanged={onChanged}
		/>
	);
}

// One action the app may take on its own, as a row with what it does and its switch on the
// right: applies at once, to the posts written for from then on. Comments always wait for the
// user's approval.
function Auto({
	title,
	help,
	enabled,
	change,
	onChanged,
}: {
	title: string;
	help: string;
	enabled: boolean;
	change: (enabled: boolean) => Promise<null>;
	onChanged: () => void;
}) {
	async function toggle(next: boolean) {
		await attempt(() => change(next));
		onChanged();
	}

	return (
		<Row label={title} help={help}>
			<Switch checked={enabled} onChange={toggle} label={title} />
		</Row>
	);
}

// The LinkedIn accounts on the Publora account, to choose the one that comments. Shown once a
// key is saved, or the mocked Publora is on (AccountsBlock).
function Accounts({ status, onChanged }: { status: Status; onChanged: () => void }) {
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
					chosen={account.platformId === status.publoraPlatform}
					onChanged={onChanged}
				/>
			))}
		</ul>
	);
}

// Which Publora the accounts come from: the mocked one while it is on, else the one of the saved
// key (its hint stands for it); null with neither.
//
// | mockPublora | publoraKeyHint | source       |
// | ----------- | -------------- | ------------ |
// | true        | any            | "mock"       |
// | false, null | "sk_…4bWn"     | "sk_…4bWn"   |
// | false, null | null           | null         |
function publoraSource(status: Status): string | null {
	if (status.mockPublora === true) return "mock";
	return status.publoraKeyHint;
}

// Loads the accounts once per source, not on every change the app announces: each load asks
// Publora over the network.
function useAccounts(source: string | null): Loaded<Linkedin[]> {
	const [loaded, setLoaded] = useState<{ source: string; accounts: Loaded<Linkedin[]> } | null>(
		null,
	);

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

	if (loaded === null || loaded.source !== source) return { state: "loading" };
	return loaded.accounts;
}

// Asks Publora for the accounts; a failure (a wrong key, no network) is raised as a toast.
async function loadAccounts(): Promise<Loaded<Linkedin[]>> {
	const result = await safeAsync(api.publoraConnections);
	const error = result.error();
	if (!error) return { state: "ready", data: result.unwrap() };
	toast(error.message);
	return { state: "failed", error: error.message };
}

function Account({
	account,
	chosen,
	onChanged,
}: {
	account: Linkedin;
	chosen: boolean;
	onChanged: () => void;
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
			<Choose
				chosen={chosen}
				onChoose={async () => {
					if (await attempt(() => api.setPubloraPlatform(account.platformId))) onChanged();
				}}
			/>
		</li>
	);
}

function Reconnect({ account }: { account: Linkedin }) {
	if (account.connectionStatus !== "reconnect_required") return null;
	return (
		<p className="text-body-sm text-warning-deep">Reconnect it on app.publora.com to comment.</p>
	);
}

function Choose({ chosen, onChoose }: { chosen: boolean; onChoose: () => void }) {
	if (chosen) return <span className="text-body-sm text-link">Comments as this account</span>;
	return (
		<Button variant="ghost" onClick={onChoose}>
			Use
		</Button>
	);
}

// What happens to the approved comments now, in a line of the group: waiting for the setup, or
// on their way; nothing while none waits.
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
