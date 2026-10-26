import { Button, Skeleton, Switch } from "@xsocial/ui";
import type { ReactNode } from "react";

import { type AccountStanding, api, attempt, type Connection, type Status } from "@/api";
import { Account } from "@/components/account/account";
import { Snippet } from "@/components/common/snippet";
import { Unavailable } from "@/components/common/unavailable";
import { PAGE_LABELS, type SettingsPage } from "@/components/navigation";
import { Org } from "@/components/org/org";
import { Advanced } from "@/components/settings/advanced";
import { ClaudeCode } from "@/components/settings/agent";
import { Appearance } from "@/components/settings/appearance";
import { CollectComments, RunBudget } from "@/components/settings/budgets";
import { Block, Column, Group, Row } from "@/components/settings/card";
import { ChromeExtension } from "@/components/settings/extension";
import { Github } from "@/components/settings/github";
import { Importance } from "@/components/settings/importance";
import { Instructions } from "@/components/settings/instructions";
import { Knowledge } from "@/components/settings/knowledge";
import { Logs } from "@/components/settings/logs";
import { Priority } from "@/components/settings/priority";
import { Publishing } from "@/components/settings/publishing";
import { Secret } from "@/components/settings/secret";
import { Section } from "@/components/settings/sections";
import { Skills } from "@/components/settings/skills/skills";
import { Tags } from "@/components/settings/tags";
import { Updates } from "@/components/settings/updates";
import { type Loaded, useCommand } from "@/hooks/command";

// The Settings screen, its pages nested under it in the sidebar (navigation.ts), opening on
// Account the first time:
//
//   Account     the user's account: who is signed in, their password, their sessions
//   Org         the org: its members, who its new leads go to, its invitations
//   Collection  the Apify token, whether runs happen at the scheduled times, what they may spend
//   Publishing  publishing through Publora, reacting and reposting on their own
//   AI          what the AI engine knows about the user (their instructions, what makes an
//               activity important, their tags, their material) and the engine itself
//   Skills      the org's skills, which the agent and the writer follow for one kind of task
//   GitHub      the token and the repositories the agent reads the product in
//   App        the window's theme, starting at login, connecting Claude Desktop, the Chrome
//               extension, the advanced views, and the app's version and its updates
export function Settings({
	page: open,
	status,
	onChanged,
	account,
	onAccountRetry,
}: {
	page: SettingsPage;
	status: Loaded<Status>;
	onChanged: () => void;
	account: AccountStanding;
	onAccountRetry: () => void;
}) {
	const [knowledge] = useCommand(api.knowledge);
	return (
		<Column title={titleOf(open)}>
			<Section section="account" open={open}>
				<Account account={account} onRetry={onAccountRetry} />
			</Section>
			<Section section="org" open={open}>
				<Org account={account} status={status} onChanged={onChanged} />
			</Section>
			<Section section="collection" open={open}>
				<WithStatus status={status}>
					{(loaded) => <Collection status={loaded} onChanged={onChanged} />}
				</WithStatus>
			</Section>
			<Section section="publishing" open={open}>
				<WithStatus status={status}>
					{(loaded) => <Publishing status={loaded} onChanged={onChanged} />}
				</WithStatus>
			</Section>
			<Section section="ai" open={open}>
				<Instructions />
				<Importance />
				<Tags />
				<Priority />
				<Knowledge knowledge={knowledge} />
				<ClaudeCode status={status} onChanged={onChanged} />
			</Section>
			<Section section="skills" open={open}>
				<Skills />
			</Section>
			<Section section="github" open={open}>
				<WithStatus status={status}>
					{(loaded) => <Github status={loaded} onChanged={onChanged} />}
				</WithStatus>
			</Section>
			<Section section="app" open={open}>
				<Appearance />
				<Group title="System">
					<LaunchAtLogin status={status} onChanged={onChanged} />
					<Advanced status={status} onChanged={onChanged} />
					<Logs />
				</Group>
				<Group title="Connections">
					<ConnectClaude />
					<ChromeExtension />
				</Group>
				<Updates status={status} onChanged={onChanged} />
			</Section>
		</Column>
	);
}

// A settings page's title: its name in the sidebar, "Account", "AI".
function titleOf(page: SettingsPage): string {
	const found = PAGE_LABELS.settings.find((each) => each.page === page);
	if (found === undefined) return "Settings";
	return found.label;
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

// The Collection page: Apify (its token and what one run may spend) and Runs (whether they
// happen at the scheduled times, and whether they collect comments).
//
//   Apify
//   Each run checks your leads one by one, the most active and important first, …
//   ┌──────────────────────────────────────────────────────────────┐
//   │ API token                                                     │
//   │ [apify_api_4b…NoP6                                   ] (Edit) │
//   ├──────────────────────────────────────────────────────────────┤
//   │ Budget per run                              $ [ 1.00 ] (Save) │
//   └──────────────────────────────────────────────────────────────┘
//   Runs
//   ┌──────────────────────────────────────────────────────────────┐
//   │ Run at the scheduled times                               [ ●] │
//   │ Collect comments                                         [● ] │
//   └──────────────────────────────────────────────────────────────┘
function Collection({ status, onChanged }: { status: Status; onChanged: () => void }) {
	return (
		<>
			<Group
				title="Apify"
				help="Each run checks your leads one by one, the most active and important first, until its budget is spent; the rest go first in the next run. A lead with nothing new costs $0.001, each new post $0.002. Runs shows how far each run got."
			>
				<ApifyToken hint={status.apifyTokenHint} onChanged={onChanged} />
				<RunBudget
					cents={status.runBudgetCents}
					runsADay={status.schedule.length}
					onChanged={onChanged}
				/>
			</Group>
			<Group title="Runs">
				<AutomaticRuns status={status} onChanged={onChanged} />
				<CollectComments enabled={status.collectComments} onChanged={onChanged} />
			</Group>
		</>
	);
}

// The Apify token the runs use.
function ApifyToken({ hint, onChanged }: { hint: string | null; onChanged: () => void }) {
	return (
		<Block
			label="API token"
			help="From console.apify.com, under Settings, then API & Integrations. Runs are billed to that account, within the budget below."
		>
			<Secret
				label="Apify API token"
				hint={hint}
				placeholder="apify_api_4bWnbAWuXzYqZfC1aBcD2eFgH3iJkL5mNoP6"
				save={api.setApifyToken}
				onSaved={onChanged}
			/>
		</Block>
	);
}

// Whether the runs at the scheduled times happen on their own; Run now works either way. Turned
// back on, they start with the next scheduled time, skipping one missed while off.
//
//   Run at the scheduled times                                  [ ●]
//   Collects your leads' activity at 08:00 and 13:00 every day. …
function AutomaticRuns({ status, onChanged }: { status: Status; onChanged: () => void }) {
	async function change(next: boolean) {
		await attempt(() => api.setAutoRun(next));
		onChanged();
	}

	return (
		<Row
			label="Run at the scheduled times"
			help={`Collects your leads' activity at ${status.schedule.join(" and ")} every day. Off, nothing is collected unless you press Run now; turned back on, runs start with the next scheduled time.`}
		>
			<Switch checked={status.autoRun} onChange={change} label="Run at the scheduled times" />
		</Row>
	);
}

// Whether the app starts, in the menu bar, when the user logs in, so the scheduled runs happen
// without opening it; a row of the System group, its switch's shape while the status loads.
//
//   Start at login                                              [ ●]
//   Runs in the menu bar so the 8am and 1pm runs happen with the window closed. …
function LaunchAtLogin({ status, onChanged }: { status: Loaded<Status>; onChanged: () => void }) {
	async function change(next: boolean) {
		await attempt(() => api.setLaunchAtLogin(next));
		onChanged();
	}

	if (status.state === "failed") return null;
	return (
		<Row
			label="Start at login"
			help="Runs in the menu bar so the 8am and 1pm runs happen with the window closed. A run missed while the computer was asleep or off happens as soon as it is back."
		>
			<LoginSwitch status={status} onChange={change} />
		</Row>
	);
}

function LoginSwitch({
	status,
	onChange,
}: {
	status: Loaded<Status>;
	onChange: (next: boolean) => void;
}) {
	if (status.state !== "ready") {
		return <Skeleton className="h-5 w-9 rounded-full" label="Loading settings" />;
	}
	return (
		<Switch
			checked={status.data.launchAtLogin}
			onChange={onChange}
			label="Start Xsocial when you log in"
		/>
	);
}

// How to give Claude Desktop (chat and Cowork) access to the app over MCP: one button that
// writes Xsocial into Claude's config, and the same entry to copy by hand for anyone who prefers.
// A block of the Connections group.
function ConnectClaude() {
	return (
		<Block
			label="Desktop AI app"
			help="Lets your desktop AI app see your leads, activity and runs, and act on them (add leads, run now, change settings). It starts Xsocial if it is not running."
		>
			<ClaudeDesktop />
			<ByHand />
		</Block>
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
