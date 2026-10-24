import { AgentContext, AgentPanel, type AgentState, CLOSED, Toasts, useAsk } from "@xsocial/ui";
import { useState } from "react";

import { type AccountStanding, api, type Status } from "@/api";
import { BackUpFirst } from "@/components/account/backup";
import { CouldNotOpen, Opening, OrgFirst, SignInFirst } from "@/components/account/door";
import { SOURCE } from "@/components/agent/source";
import { Analytics } from "@/components/analytics/analytics";
import { Content } from "@/components/content/content";
import { Activity } from "@/components/feed/feed";
import { Frame } from "@/components/frame";
import { Leads } from "@/components/leads/leads";
import { current, orgOf } from "@/components/org/org";
import { Runs } from "@/components/runs/runs";
import { Schedules } from "@/components/schedules/schedules";
import { Settings } from "@/components/settings/settings";
import { Sidebar, TAB_LABELS, type Tab } from "@/components/sidebar";
import { AdvancedContext } from "@/hooks/advanced";
import { type Loaded, useCommand } from "@/hooks/command";

// The window: the app itself once the user may use it, or what they must do first (`Door`), with
// the toasts over either. The account loads quietly, and again with every change: signing in or
// out, or a session ending elsewhere, switches the window at once.
export function App() {
	const [account, reloadAccount] = useCommand(api.account, "", { quiet: true });
	return (
		<>
			<Door account={account} onRetry={reloadAccount} />
			<Toasts />
		</>
	);
}

// What opens, by where the device stands:
//
// | account                               | shows                          |
// | ------------------------------------- | ------------------------------ |
// | loading                               | the card's skeleton            |
// | could not be read                     | why, and Try again             |
// | signed out                            | sign in, or create an account  |
// | signed in, in no org                  | join or create an org          |
// | signed in, in an org                  | the backup until done, the app |
// | unreachable (offline, with a session) | the backup until done, the app |
function Door({ account, onRetry }: { account: Loaded<AccountStanding>; onRetry: () => void }) {
	if (account.state === "loading") return <Opening />;
	if (account.state === "failed") return <CouldNotOpen error={account.error} onRetry={onRetry} />;
	const standing = account.data;
	if (standing.state === "signed-out") return <SignInFirst />;
	if (standing.state === "signed-in" && current(standing) === null) {
		return <OrgFirst email={standing.user.email} />;
	}
	return <BackedUp account={standing} onAccountRetry={onRetry} />;
}

// The app, once this device's data is in the cloud: until then, only the backup
// (`BackUpFirst`), once, after the update that brings the cloud; the native side holds the same
// (src-tauri/src/backup.rs).
function BackedUp({
	account,
	onAccountRetry,
}: {
	account: AccountStanding;
	onAccountRetry: () => void;
}) {
	const [backup, reloadBackup] = useCommand(api.backup);
	if (backup.state === "loading") return <Opening />;
	if (backup.state === "failed")
		return <CouldNotOpen error={backup.error} onRetry={reloadBackup} />;
	if (backup.data.needed) return <BackUpFirst backup={backup.data} />;
	return <Workspace account={account} onAccountRetry={onAccountRetry} />;
}

// The app, Linear-style: the sidebar, and beside it the screen picked in it, in its panel
// (frame.tsx); and the Xsocial agent's panel, which any screen can open (`useAgent`,
// @xsocial/ui). The window itself never scrolls; the screen does, in its panel. Where the monitor
// stands is loaded once here, since the sidebar and several screens show it.
function Workspace({
	account,
	onAccountRetry,
}: {
	account: AccountStanding;
	onAccountRetry: () => void;
}) {
	const [tab, setTab] = useState<Tab>("activity");
	const [status, reloadStatus] = useCommand(api.status);
	const [agent, setAgent] = useState<AgentState>(CLOSED);
	const ask = useAsk(setAgent);

	return (
		<AgentContext.Provider value={ask}>
			<AdvancedContext.Provider value={advanced(status)}>
				<div className="flex h-screen overflow-hidden bg-canvas">
					<Sidebar tab={tab} onTab={setTab} status={status} account={account} />
					<Frame title={TAB_LABELS[tab]} screen={tab}>
						<Screen
							tab={tab}
							status={status}
							account={account}
							onTab={setTab}
							onSettingsChanged={reloadStatus}
							onAccountRetry={onAccountRetry}
						/>
					</Frame>
					<AgentPanel source={SOURCE} state={agent} onChange={setAgent} />
				</div>
			</AdvancedContext.Provider>
		</AgentContext.Provider>
	);
}

// Whether the advanced views show: the setting, once the status is loaded; off until then.
function advanced(status: Loaded<Status>): boolean {
	if (status.state !== "ready") return false;
	return status.data.advanced;
}

function Screen({
	tab,
	status,
	account,
	onTab,
	onSettingsChanged,
	onAccountRetry,
}: {
	tab: Tab;
	status: Loaded<Status>;
	account: AccountStanding;
	onTab: (tab: Tab) => void;
	onSettingsChanged: () => void;
	onAccountRetry: () => void;
}) {
	if (tab === "schedules") return <Schedules status={status} />;
	if (tab === "leads") return <Leads org={orgOf(account)} />;
	if (tab === "content") return <Content />;
	if (tab === "runs") return <Runs status={status} />;
	if (tab === "analytics") return <Analytics />;
	if (tab === "settings") {
		return (
			<Settings
				status={status}
				onChanged={onSettingsChanged}
				account={account}
				onAccountRetry={onAccountRetry}
			/>
		);
	}
	return <Activity status={status} onTab={onTab} />;
}
