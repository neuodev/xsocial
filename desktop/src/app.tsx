import { AgentContext, AgentPanel, type AgentState, CLOSED, Toasts, useAsk } from "@xsocial/ui";
import { useState } from "react";

import { api, type Signed, type Status } from "@/api";
import { SOURCE } from "@/components/agent/source";
import { Analytics } from "@/components/analytics/analytics";
import { Activity } from "@/components/feed/feed";
import { Header, type Tab } from "@/components/header";
import { Leads } from "@/components/leads/leads";
import { Refs } from "@/components/refs/refs";
import { Runs } from "@/components/runs/runs";
import { Schedules } from "@/components/schedules/schedules";
import { Settings } from "@/components/settings/settings";
import { AdvancedContext } from "@/hooks/advanced";
import { type Loaded, useCommand } from "@/hooks/command";

// The window: the header over the screen picked in it, and the Xsocial agent's panel, which any
// screen can open (`useAgent`, @xsocial/ui). Where the monitor stands, and the account with
// Xsocial's server, are loaded once here, since the header and screens show them. The account
// loads quietly: the server may be out of reach, and nothing else waits on it.
export function App() {
	const [tab, setTab] = useState<Tab>("activity");
	const [status, reloadStatus] = useCommand(api.status);
	const [account, reloadAccount] = useCommand(api.account, "", { quiet: true });
	const [agent, setAgent] = useState<AgentState>(CLOSED);
	const ask = useAsk(setAgent);

	return (
		<AgentContext.Provider value={ask}>
			<AdvancedContext.Provider value={advanced(status)}>
				<div className="min-h-screen">
					<Header tab={tab} onTab={setTab} status={status} account={account} />
					<Screen
						tab={tab}
						status={status}
						account={account}
						onTab={setTab}
						onSettingsChanged={reloadStatus}
						onAccountRetry={reloadAccount}
					/>
					<AgentPanel source={SOURCE} state={agent} onChange={setAgent} />
					<Toasts />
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
	account: Loaded<Signed | null>;
	onTab: (tab: Tab) => void;
	onSettingsChanged: () => void;
	onAccountRetry: () => void;
}) {
	if (tab === "schedules") return <Schedules status={status} />;
	if (tab === "leads") return <Leads />;
	if (tab === "refs") return <Refs />;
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
