import { Button, Page, Skeleton, Switch } from "@xsocial/ui";
import { type ReactNode, useState } from "react";

import { type AccountStanding, api, attempt, type Connection, type Status } from "@/api";
import { Account } from "@/components/account/account";
import { Snippet } from "@/components/common/snippet";
import { Unavailable } from "@/components/common/unavailable";
import { Org } from "@/components/org/org";
import { Advanced } from "@/components/settings/advanced";
import { ClaudeCode } from "@/components/settings/agent";
import { Appearance } from "@/components/settings/appearance";
import { Budgets } from "@/components/settings/budgets";
import { Card } from "@/components/settings/card";
import { ChromeExtension } from "@/components/settings/extension";
import { Importance } from "@/components/settings/importance";
import { Instructions } from "@/components/settings/instructions";
import { Knowledge } from "@/components/settings/knowledge";
import { Priority } from "@/components/settings/priority";
import { Publishing } from "@/components/settings/publishing";
import { Secret } from "@/components/settings/secret";
import { Section, type Section as SectionName, SectionTabs } from "@/components/settings/sections";
import { Tags } from "@/components/settings/tags";
import { Updates } from "@/components/settings/updates";
import { type Loaded, useCommand } from "@/hooks/command";

// The Settings screen, in tabs (sections.tsx), opening on Account:
//
//   Account     the user's account: who is signed in, their password, their sessions
//   Org         the org: its members, who its new leads go to, its invitations
//   Collection  the Apify token, whether runs happen at the scheduled times, what they may spend
//   Publishing  publishing through Publora, reacting and reposting on their own
//   AI          what the AI engine knows about the user (their instructions, what makes an
//               activity important, their tags, their material) and the engine itself
//   App         the window's theme, starting at login, connecting Claude Desktop, the Chrome
//               extension, the advanced views, and the app's version and its updates
export function Settings({
	status,
	onChanged,
	account,
	onAccountRetry,
}: {
	status: Loaded<Status>;
	onChanged: () => void;
	account: AccountStanding;
	onAccountRetry: () => void;
}) {
	const [knowledge] = useCommand(api.knowledge);
	const [open, setOpen] = useState<SectionName>("account");
	return (
		<Page eyebrow="Preferences" title="Settings">
			<SectionTabs open={open} onOpen={setOpen} />
			<div className="flex flex-col gap-4">
				<Section section="account" open={open}>
					<Account account={account} onRetry={onAccountRetry} />
				</Section>
				<Section section="org" open={open}>
					<Org account={account} status={status} onChanged={onChanged} />
				</Section>
				<Section section="collection" open={open}>
					<WithStatus status={status}>
						{(loaded) => (
							<>
								<ApifyToken hint={loaded.apifyTokenHint} onChanged={onChanged} />
								<AutomaticRuns status={loaded} onChanged={onChanged} />
								<Budgets status={loaded} onChanged={onChanged} />
							</>
						)}
					</WithStatus>
				</Section>
				<Section section="publishing" open={open}>
					<WithStatus status={status}>
						{(loaded) => <Publishing status={loaded} onChanged={onChanged} />}
					</WithStatus>
				</Section>
				<Section section="ai" open={open}>
					<Instructions knowledge={knowledge} />
					<Importance />
					<Tags />
					<Priority />
					<Knowledge knowledge={knowledge} />
					<ClaudeCode status={status} onChanged={onChanged} />
				</Section>
				<Section section="app" open={open}>
					<Appearance />
					<WithStatus status={status}>
						{(loaded) => <LaunchAtLogin enabled={loaded.launchAtLogin} onChanged={onChanged} />}
					</WithStatus>
					<ConnectClaude />
					<ChromeExtension />
					<Advanced status={status} onChanged={onChanged} />
					<Updates status={status} onChanged={onChanged} />
				</Section>
			</div>
		</Page>
	);
}

// The cards that read the status, once it is loaded: their skeleton meanwhile, and a note when
// it could not be loaded (its toast says why).
function WithStatus({
	status,
	children,
}: {
	status: Loaded<Status>;
	children: (status: Status) => ReactNode;
}) {
	if (status.state === "loading") {
		return <Skeleton className="h-40 w-full rounded-md" label="Loading settings" />;
	}
	if (status.state === "failed") return <Unavailable what="the settings" />;
	return <>{children(status.data)}</>;
}

// The Apify token the runs use.
function ApifyToken({ hint, onChanged }: { hint: string | null; onChanged: () => void }) {
	return (
		<Card
			title="Apify API token"
			help="From console.apify.com, under Settings, then API & Integrations. Runs are billed to that account, within the budget below."
		>
			<Secret
				label="Apify API token"
				hint={hint}
				placeholder="apify_api_4bWnbAWuXzYqZfC1aBcD2eFgH3iJkL5mNoP6"
				save={api.setApifyToken}
				onSaved={onChanged}
			/>
		</Card>
	);
}

// Whether the runs at the scheduled times happen on their own; Run now works either way. Turned
// back on, they start with the next scheduled time, skipping one missed while off.
//
//   Automatic runs
//   Collects your leads' activity at 08:00 and 13:00 every day. …
//   Run at the scheduled times                                  [ ●]
function AutomaticRuns({ status, onChanged }: { status: Status; onChanged: () => void }) {
	async function change(next: boolean) {
		await attempt(() => api.setAutoRun(next));
		onChanged();
	}

	return (
		<Card
			title="Automatic runs"
			help={`Collects your leads' activity at ${status.schedule.join(" and ")} every day. Off, nothing is collected unless you press Run now; turned back on, runs start with the next scheduled time.`}
		>
			<div className="flex items-center gap-3">
				<p className="flex-1 text-label-sm text-ink">Run at the scheduled times</p>
				<Switch checked={status.autoRun} onChange={change} label="Run at the scheduled times" />
			</div>
		</Card>
	);
}

// Whether the app starts, in the menu bar, when the user logs in, so the scheduled runs happen
// without opening it.
function LaunchAtLogin({ enabled, onChanged }: { enabled: boolean; onChanged: () => void }) {
	async function change(next: boolean) {
		await attempt(() => api.setLaunchAtLogin(next));
		onChanged();
	}

	return (
		<Card
			title="Start at login"
			help="Runs in the menu bar so the 8am and 1pm runs happen with the window closed. A run missed while the computer was asleep or off happens as soon as it is back."
		>
			<div className="flex items-center gap-3">
				<p className="flex-1 text-label-sm text-ink">Start Xsocial when you log in</p>
				<Switch checked={enabled} onChange={change} label="Start Xsocial when you log in" />
			</div>
		</Card>
	);
}

// How to give Claude Desktop (chat and Cowork) access to the app over MCP: one button that
// writes Xsocial into Claude's config, and the same entry to copy by hand for anyone who prefers.
function ConnectClaude() {
	return (
		<Card
			title="Desktop AI app"
			help="Lets your desktop AI app see your leads, activity and runs, and act on them (add leads, run now, change settings). It starts Xsocial if it is not running."
		>
			<ClaudeDesktop />
			<ByHand />
		</Card>
	);
}

// The one-click setup: Add while Xsocial is not in Claude Desktop, Update after the app moved,
// and once it is there, a note to restart Claude with Remove beside it.
function ClaudeDesktop() {
	const [setup, reload] = useCommand(api.claudeDesktop);

	async function change(action: () => Promise<unknown>) {
		await attempt(action);
		reload();
	}

	if (setup.state === "loading") return <Skeleton className="h-8 w-56" />;
	if (setup.state === "failed") return <Unavailable what="the desktop app's setup" />;
	const { added, current } = setup.data;
	if (added && current) {
		return (
			<div className="flex items-center gap-3">
				<p className="flex-1 text-body-md text-ink">
					Added. If the app was open, quit and reopen it to start using Xsocial there.
				</p>
				<Button variant="ghost" onClick={() => change(api.removeFromClaudeDesktop)}>
					Remove
				</Button>
			</div>
		);
	}
	const action = added ? "Update in Claude Desktop" : "Add to Claude Desktop";
	return (
		<div className="flex items-center gap-3">
			<Button variant="primary" onClick={() => change(api.addToClaudeDesktop)}>
				{action}
			</Button>
			<NotInstalled installed={setup.data.installed} />
		</div>
	);
}

function NotInstalled({ installed }: { installed: boolean }) {
	if (installed) return null;
	return (
		<p className="text-body-sm text-mute">
			Claude Desktop does not seem to be installed yet: get it from claude.ai/download.
		</p>
	);
}

// The entry to paste into Claude Desktop's config by hand, folded away.
function ByHand() {
	const [connection] = useCommand(api.mcpConnection);
	return (
		<details className="group">
			<summary className="cursor-pointer text-body-sm text-mute hover:text-ink">
				Set it up by hand
			</summary>
			<div className="mt-3">
				<ConnectionBody connection={connection} />
			</div>
		</details>
	);
}

function ConnectionBody({ connection }: { connection: Loaded<Connection> }) {
	if (connection.state === "loading") return <Skeleton className="h-24 w-full" />;
	if (connection.state === "failed") return <Unavailable what="the connection details" />;
	return (
		<Snippet
			label="In the app, open Settings, Developer, Edit Config, add this to the file, then restart it."
			text={connection.data.claudeDesktop}
		/>
	);
}
