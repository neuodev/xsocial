import { AgentPanel, type AgentState, CLOSED, Toasts } from "@xsocial/ui";
import { useCallback, useState } from "react";

import { api, type Status } from "@/api";
import { SOURCE } from "@/components/agent/source";
import { Analytics } from "@/components/analytics/analytics";
import { Activity } from "@/components/feed/feed";
import { Header, type Tab } from "@/components/header";
import { Leads } from "@/components/leads/leads";
import { Runs } from "@/components/runs/runs";
import { Schedules } from "@/components/schedules/schedules";
import { Settings } from "@/components/settings/settings";
import { AdvancedContext } from "@/hooks/advanced";
import { AgentContext, type AskRequest } from "@/hooks/agent";
import { type Loaded, useCommand } from "@/hooks/command";

// The window: the header over the screen picked in it, and the Xsocial agent's panel, which any
// screen can open (hooks/agent.ts). Where the monitor stands is loaded once here, since the header
// and several screens show it.
export function App() {
	const [tab, setTab] = useState<Tab>("activity");
	const [status, reloadStatus] = useCommand(api.status);
	const [agent, setAgent] = useState<AgentState>(CLOSED);

	// With a draft: a new chat, the draft in its box. Without: the chat the user was in.
	const ask = useCallback((request?: AskRequest) => {
		setAgent((current) => {
			if (request === undefined) return { ...current, open: true };
			return {
				open: true,
				chatId: null,
				draft: request.draft,
				proposalId: request.proposalId,
				draftKey: current.draftKey + 1,
			};
		});
	}, []);

	return (
		<AgentContext.Provider value={ask}>
			<AdvancedContext.Provider value={advanced(status)}>
				<div className="min-h-screen">
					<Header tab={tab} onTab={setTab} status={status} />
					<Screen tab={tab} status={status} onTab={setTab} onSettingsChanged={reloadStatus} />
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
	onTab,
	onSettingsChanged,
}: {
	tab: Tab;
	status: Loaded<Status>;
	onTab: (tab: Tab) => void;
	onSettingsChanged: () => void;
}) {
	if (tab === "schedules") return <Schedules status={status} />;
	if (tab === "leads") return <Leads />;
	if (tab === "runs") return <Runs status={status} />;
	if (tab === "analytics") return <Analytics />;
	if (tab === "settings") return <Settings status={status} onChanged={onSettingsChanged} />;
	return <Activity status={status} onTab={onTab} />;
}
