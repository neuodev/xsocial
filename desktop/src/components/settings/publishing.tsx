import { safeAsync } from "@xsocial/common";
import { Avatar, Button, Skeleton, Switch } from "@xsocial/ui";
import { useEffect, useState } from "react";

import { api, attempt, type Linkedin, type Status } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Card } from "@/components/settings/card";
import { DailyLimit } from "@/components/settings/limit";
import { Secret } from "@/components/settings/secret";
import { plural } from "@/format";
import type { Loaded } from "@/hooks/command";
import { toast } from "@/toasts";

// Publishing approved comments on LinkedIn through Publora: the API key, then which connected
// LinkedIn account comments. Until both are set, approved comments wait in the queue. Then
// whether it schedules at all (off, the user engages by hand), and only while it does, the
// reactions and reposts the app may make on its own, each with its own switch, and last the most
// of one person's posts and comments engaged with a day.
export function Publishing({ status, onChanged }: { status: Status; onChanged: () => void }) {
	return (
		<Card
			title="Publishing on LinkedIn"
			help="Approved comments are posted through Publora, one at a time, 10 to 20 minutes apart, from 9am to 9pm; Post now posts at once. Get the API key on app.publora.com, under Settings, then API."
			keywords={[
				"Publora API key",
				"LinkedIn account",
				"Schedule through Publora",
				"scheduling",
				"by hand",
				"queue",
				"Like on its own",
				"Repost on its own",
				"react",
				"automatic",
				"Limit per person a day",
				"per lead",
				"daily",
			]}
		>
			<Secret
				label="Publora API key"
				hint={status.publoraKeyHint}
				placeholder="sk_publora_4bWnbAWuXzYqZfC1aBcD2eFgH3iJkL5m"
				save={api.setPubloraKey}
				onSaved={onChanged}
			/>
			<Accounts status={status} onChanged={onChanged} />
			<Queue status={status} />
			<Auto
				title="Schedule through Publora"
				help="The reactions, reposts and comments you schedule go out on LinkedIn through Publora, paced in the queue. Turn this off to react, repost and comment on LinkedIn yourself: nothing can be scheduled, and the queue pauses until you turn it back on."
				enabled={status.scheduling}
				change={api.setScheduling}
				onChanged={onChanged}
			/>
			<OnItsOwn status={status} onChanged={onChanged} />
			<DailyLimit status={status} onChanged={onChanged} />
		</Card>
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

// One action the app may take on its own, as a switch with what it does: applies at once, to
// the posts written for from then on. Comments always wait for the user's approval.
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
		<div className="flex items-start gap-3 border-hairline-soft border-t pt-3">
			<div className="flex-1">
				<p className="text-label-sm text-ink">{title}</p>
				<p className="text-body-sm text-mute">{help}</p>
			</div>
			<Switch checked={enabled} onChange={toggle} label={title} />
		</div>
	);
}

// The LinkedIn accounts on the Publora account, to choose the one that comments. Shown once a
// key is saved.
function Accounts({ status, onChanged }: { status: Status; onChanged: () => void }) {
	const accounts = useAccounts(status.publoraKeyHint);
	if (status.publoraKeyHint === null) return null;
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

// Loads the accounts once per saved key (its hint stands for it), not on every change the app
// announces: each load asks Publora over the network.
function useAccounts(keyHint: string | null): Loaded<Linkedin[]> {
	const [loaded, setLoaded] = useState<{ key: string; accounts: Loaded<Linkedin[]> } | null>(null);

	useEffect(() => {
		if (keyHint === null) return;
		let current = true;
		loadAccounts().then((accounts) => {
			if (current) setLoaded({ key: keyHint, accounts });
		});
		return () => {
			current = false;
		};
	}, [keyHint]);

	if (loaded === null || loaded.key !== keyHint) return { state: "loading" };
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
	const name = accountName(account);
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

// An account's name as Publora knows it, or its id when it has none.
function accountName(account: Linkedin): string {
	if (account.displayName) return account.displayName;
	if (account.username) return account.username;
	return account.platformId;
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

// What happens to the approved comments now: waiting for the setup, or on their way.
function Queue({ status }: { status: Status }) {
	if (status.queued === 0) return null;
	const comments = plural(status.queued, "approved comment", "approved comments");
	if (status.publoraKeyHint === null || status.publoraPlatform === null) {
		return (
			<p className="text-body-sm text-warning-deep">
				{comments} will wait until an account is chosen.
			</p>
		);
	}
	return <p className="text-body-sm text-mute">{comments} queued to publish.</p>;
}
