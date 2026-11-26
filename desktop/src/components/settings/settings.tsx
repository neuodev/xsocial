import { Button, Skeleton, Switch } from "@xsocial/ui";
import { type ReactNode, startTransition, useOptimistic } from "react";

import {
	type AccountStanding,
	api,
	type ClaudeSetup,
	type Connection,
	type Status,
	toastFailure,
} from "@/api";
import { Account } from "@/components/account/account";
import { Snippet } from "@/components/common/snippet";
import { Unavailable } from "@/components/common/unavailable";
import { PAGE_LABELS, type SettingsPage } from "@/components/navigation";
import { Org, orgOf } from "@/components/org/org";
import { Advanced } from "@/components/settings/advanced";
import { ClaudeCode } from "@/components/settings/agent";
import { Appearance } from "@/components/settings/appearance";
import { CollectComments, PostsPerLead, RunBudget } from "@/components/settings/budgets";
import { Block, Column, Group, Row } from "@/components/settings/card";
import { ChromeExtension } from "@/components/settings/extension";
import { Github } from "@/components/settings/github";
import { LinkedinHealth } from "@/components/settings/health";
import { Importance } from "@/components/settings/importance";
import { Instructions } from "@/components/settings/instructions";
import { Knowledge } from "@/components/settings/knowledge";
import { Logs } from "@/components/settings/logs";
import { Priority } from "@/components/settings/priority";
import { Publishing } from "@/components/settings/publishing";
import { Publora, signedUserOf } from "@/components/settings/publora";
import { Secret } from "@/components/settings/secret";
import { Section } from "@/components/settings/sections";
import { Skills } from "@/components/settings/skills/skills";
import { StageSettings } from "@/components/settings/stages";
import { CompanyTags, LeadTags, Tags } from "@/components/settings/tags";
import { Updates } from "@/components/settings/updates";
import { type Loaded, useCommand } from "@/hooks/command";
import { useSaved } from "@/hooks/optimistic/saved";

/**
 * The Settings screen, its pages nested under it in the sidebar (navigation.ts), opening on
 * Account the first time:
 *
 *   Account     the user's account: who is signed in, their password, their sessions
 *   Org         the org: its members, who its new leads go to, its invitations, and the numbers
 *               its leads' stages are decided by (stages.tsx)
 *   Collection  the Apify token, whether runs happen at the scheduled times, what they may spend
 *   LinkedIn health  the profiles the member's LinkedIn account viewed against their plan's
 *               limits, and for an admin, each plan's limits and every member's counts
 *   Publishing  publishing through Publora, reacting and reposting on their own
 *   Publora     the org's Publora keys and the social accounts they reach, whose each is
 *   AI          what the AI engine knows about the user (their instructions, what makes an
 *               activity important, their tags, their material) and the engine itself
 *   Skills      the org's skills, which the agent and the writer follow for one kind of task
 *   GitHub      the token and the repositories the agent reads the product in
 *   App         the window's theme, starting at login, connecting Claude Desktop, the Chrome
 *               extension, the advanced views, and the app's version and its updates
 *
 * Every action is optimistic (AGENTS.md, React): what it changes shows at once, and holds until
 * what it reads loads again. `onChanged` reloads the status, and settles once it has, for the
 * actions on the status's settings to await (saved.ts).
 */
export function Settings({
	page: openPage,
	status,
	onChanged,
	account,
	onAccountRetry,
}: {
	/** The page open, under Settings in the sidebar. */
	page: SettingsPage;
	/** The app's status, which most pages' settings read. */
	status: Loaded<Status>;
	/** Loads the status again, settling once it has. */
	onChanged: () => Promise<void>;
	/** The signed-in user's account, as last loaded. */
	account: AccountStanding;
	/** Loads the account again, settling once it has, for the Account page's changes to await. */
	onAccountRetry: () => Promise<void>;
}) {
	const [knowledge, reloadKnowledge] = useCommand(api.knowledge, "", {
		topics: ["knowledge", "settings"],
	});
	return (
		<Column title={writePageTitle(openPage)}>
			<Section section="account" open={openPage}>
				<Account account={account} onRetry={onAccountRetry} />
			</Section>
			<Section section="org" open={openPage}>
				<Org account={account} status={status} onChanged={onChanged} />
				<StageSettings isAdmin={orgOf(account)?.role === "admin"} />
			</Section>
			<Section section="collection" open={openPage}>
				<WithStatus status={status}>
					{(loadedStatus) => <Collection status={loadedStatus} onChanged={onChanged} />}
				</WithStatus>
			</Section>
			<Section section="linkedin" open={openPage}>
				<WithStatus status={status}>
					{(loadedStatus) => (
						<LinkedinHealth visits={loadedStatus.visits} account={account} onChanged={onChanged} />
					)}
				</WithStatus>
			</Section>
			<Section section="publishing" open={openPage}>
				<WithStatus status={status}>
					{(loadedStatus) => (
						<Publishing
							status={loadedStatus}
							userId={signedUserOf(account)}
							onChanged={onChanged}
						/>
					)}
				</WithStatus>
			</Section>
			<Section section="publora" open={openPage}>
				<Publora account={account} />
			</Section>
			<Section section="ai" open={openPage}>
				<Instructions />
				<Importance />
				<Tags />
				<Priority />
				<LeadTags />
				<CompanyTags />
				<Knowledge knowledge={knowledge} reload={reloadKnowledge} />
				<ClaudeCode status={status} onChanged={onChanged} />
			</Section>
			<Section section="skills" open={openPage}>
				<Skills />
			</Section>
			<Section section="github" open={openPage}>
				<WithStatus status={status}>
					{(loadedStatus) => <Github status={loadedStatus} onChanged={onChanged} />}
				</WithStatus>
			</Section>
			<Section section="app" open={openPage}>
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

/** Writes a settings page's title: its name in the sidebar, "Account", "AI". */
function writePageTitle(page: SettingsPage): string {
	const labelledPage = PAGE_LABELS.settings.find((pageEntry) => pageEntry.page === page);
	if (labelledPage === undefined) return "Settings";
	return labelledPage.label;
}

/**
 * The cards that read the status, once it is loaded: their skeleton meanwhile, and a note when
 * it could not be loaded (its toast says why).
 */
function WithStatus({
	status,
	children,
}: {
	status: Loaded<Status>;
	/** The cards, given the status once it is loaded. */
	children: (status: Status) => ReactNode;
}) {
	if (status.state === "loading") {
		return <Skeleton className="h-40 w-full rounded-md" label="Loading settings" />;
	}
	if (status.state === "failed") return <Unavailable what="the settings" />;
	return <>{children(status.data)}</>;
}

/**
 * The Collection page: Apify (its token and what one run may spend) and Runs (whether they
 * happen at the scheduled times, how many posts they collect per lead, and whether they collect
 * comments).
 *
 *   Apify
 *   Each run checks your leads one by one, the most active and important first, …
 *   ┌──────────────────────────────────────────────────────────────┐
 *   │ API token                                                     │
 *   │ [apify_api_4b…NoP6                                   ] (Edit) │
 *   ├──────────────────────────────────────────────────────────────┤
 *   │ Budget per run                              $ [ 1.00 ] (Save) │
 *   └──────────────────────────────────────────────────────────────┘
 *   Runs
 *   ┌──────────────────────────────────────────────────────────────┐
 *   │ Run at the scheduled times                               [ ●] │
 *   │ Posts per lead                                   [ 2 ] (Save) │
 *   │ Collect comments                                         [● ] │
 *   └──────────────────────────────────────────────────────────────┘
 */
function Collection({ status, onChanged }: { status: Status; onChanged: () => Promise<void> }) {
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
				<PostsPerLead posts={status.postsPerLead} onChanged={onChanged} />
				<CollectComments enabled={status.collectComments} onChanged={onChanged} />
			</Group>
		</>
	);
}

/**
 * The Apify token the runs use. A secret, only ever shown as the app's hint of it, so it shows
 * once the app has saved it, not optimistically.
 */
function ApifyToken({
	hint,
	onChanged,
}: {
	/** The app's hint of the token saved, "apify_api_4b…NoP6"; null before one is. */
	hint: string | null;
	/** Loads the status again, once the token is saved. */
	onChanged: () => void;
}) {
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

/**
 * Whether the runs at the scheduled times happen on their own; Run now works either way. Turned
 * back on, they start with the next scheduled time, skipping one missed while off. The switch
 * turns at once (saved.ts).
 *
 *   Run at the scheduled times                                  [ ●]
 *   Collects your leads' activity at 08:00 and 13:00 every day. …
 */
function AutomaticRuns({ status, onChanged }: { status: Status; onChanged: () => Promise<void> }) {
	const [autoRun, saveAutoRun] = useSaved({
		saved: status.autoRun,
		save: api.setAutoRun,
		reload: onChanged,
	});
	return (
		<Row
			label="Run at the scheduled times"
			help={`Collects your leads' activity at ${status.schedule.join(" and ")} every day. Off, nothing is collected unless you press Run now; turned back on, runs start with the next scheduled time.`}
		>
			<Switch checked={autoRun} onChange={saveAutoRun} label="Run at the scheduled times" />
		</Row>
	);
}

/**
 * Whether the app starts, in the menu bar, when the user logs in, so the scheduled runs happen
 * without opening it; a row of the System group, its switch's shape while the status loads.
 *
 *   Start at login                                              [ ●]
 *   Runs in the menu bar so the 8am and 1pm runs happen with the window closed. …
 */
function LaunchAtLogin({
	status,
	onChanged,
}: {
	status: Loaded<Status>;
	/** Loads the status again, settling once it has. */
	onChanged: () => Promise<void>;
}) {
	if (status.state === "failed") return null;
	return (
		<Row
			label="Start at login"
			help="Runs in the menu bar so the 8am and 1pm runs happen with the window closed. A run missed while the computer was asleep or off happens as soon as it is back."
		>
			<LoginSwitch status={status} onChanged={onChanged} />
		</Row>
	);
}

/** The start-at-login switch: its shape while the status loads, then the switch itself. */
function LoginSwitch({
	status,
	onChanged,
}: {
	status: Loaded<Status>;
	/** Loads the status again, settling once it has. */
	onChanged: () => Promise<void>;
}) {
	if (status.state !== "ready") {
		return <Skeleton className="h-5 w-9 rounded-full" label="Loading settings" />;
	}
	return <LoginToggle saved={status.data.launchAtLogin} onChanged={onChanged} />;
}

/** The switch itself, once the status is loaded: it turns at once (saved.ts). */
function LoginToggle({
	saved,
	onChanged,
}: {
	/** Whether the app starts at login, as the app has it saved. */
	saved: boolean;
	/** Loads the status again, settling once it has. */
	onChanged: () => Promise<void>;
}) {
	const [launchesAtLogin, saveLaunchAtLogin] = useSaved({
		saved,
		save: api.setLaunchAtLogin,
		reload: onChanged,
	});
	return (
		<Switch
			checked={launchesAtLogin}
			onChange={saveLaunchAtLogin}
			label="Start Xsocial when you log in"
		/>
	);
}

/**
 * How to give Claude Desktop (chat and Cowork) access to the app over MCP: one button that
 * writes Xsocial into Claude's config, and the same entry to copy by hand for anyone who prefers.
 * A block of the Connections group.
 */
function ConnectClaude() {
	return (
		<Block
			label="Desktop AI app"
			help="Lets your desktop AI app see your leads, activity and runs, and act on them (add leads, run now, change settings). It starts Xsocial if it is not running."
		>
			<ClaudeDesktop />
			<ManualSetup />
		</Block>
	);
}

/**
 * The one-click setup: Add while Xsocial is not in Claude Desktop, Update after the app moved,
 * and once it is there, a note to restart Claude with Remove beside it. Optimistic (AGENTS.md,
 * React): adding shows the note, and removing the button, at once, held until the setup loads
 * again; a refusal toasts, and the reload puts back what is true.
 */
function ClaudeDesktop() {
	const [claudeSetup, reloadSetup] = useCommand(api.claudeDesktop, "", { topics: [] });
	const [shownSetup, showSetup] = useOptimistic(claudeSetup, applySetupChange);

	/**
	 * Shows the entry `added` (or removed) at once, runs `command`, then holds it until the setup
	 * has loaded again.
	 */
	function changeEntry({
		added,
		command,
	}: {
		/** Whether the entry is added (or updated), or removed. */
		added: boolean;
		/** Asks the app to add or remove it. */
		command: () => Promise<unknown>;
	}) {
		startTransition(async () => {
			showSetup(added);
			await toastFailure(command());
			await reloadSetup();
		});
	}

	if (shownSetup.state === "loading") return <Skeleton className="h-8 w-56" />;
	if (shownSetup.state === "failed") return <Unavailable what="the desktop app's setup" />;

	// In Claude Desktop, starting this copy: the note to restart Claude, and Remove.
	if (shownSetup.data.added && shownSetup.data.current) {
		return (
			<div className="flex items-center gap-3">
				<p className="flex-1 text-body-md text-ink">
					Added. If the app was open, quit and reopen it to start using Xsocial there.
				</p>
				<Button
					variant="ghost"
					onClick={() => changeEntry({ added: false, command: api.removeFromClaudeDesktop })}
				>
					Remove
				</Button>
			</div>
		);
	}

	// In Claude Desktop but starting another copy (the app moved): Update; not in it: Add.
	return (
		<div className="flex items-center gap-3">
			<Button
				variant="primary"
				onClick={() => changeEntry({ added: true, command: api.addToClaudeDesktop })}
			>
				{writeSetupLabel(shownSetup.data.added)}
			</Button>
			<NotInstalled installed={shownSetup.data.installed} />
		</div>
	);
}

/** Writes the setup button's label: "Update in Claude Desktop" once added, else "Add to …". */
function writeSetupLabel(added: boolean): string {
	if (added) return "Update in Claude Desktop";
	return "Add to Claude Desktop";
}

/**
 * The setup as it shows once the entry is added (or updated, so it starts this copy) or removed,
 * before Claude Desktop's config is read again; nothing changes while it loads.
 *
 * | before (added, current) | added | after (added, current) |
 * | ----------------------- | ----- | ---------------------- |
 * | false, false            | true  | true, true             |
 * | true, false             | true  | true, true             |
 * | true, true              | false | false, true            |
 */
function applySetupChange(shownSetup: Loaded<ClaudeSetup>, added: boolean): Loaded<ClaudeSetup> {
	if (shownSetup.state !== "ready") return shownSetup;
	if (added) return { state: "ready", data: { ...shownSetup.data, added, current: true } };
	return { state: "ready", data: { ...shownSetup.data, added } };
}

/** Where to get Claude Desktop, while it does not seem installed; nothing once it is. */
function NotInstalled({ installed }: { installed: boolean }) {
	if (installed) return null;
	return (
		<p className="text-body-sm text-mute">
			Claude Desktop does not seem to be installed yet: get it from claude.ai/download.
		</p>
	);
}

/** The entry to paste into Claude Desktop's config by hand, folded away. */
function ManualSetup() {
	const [connection] = useCommand(api.mcpConnection, "", { topics: [] });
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

/**
 * The entry to paste, with where to paste it: a skeleton while it loads, a note when it could not
 * be (its toast says why).
 */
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
