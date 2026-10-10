import { useState } from "react";

import { api, type Status } from "@/api";
import { Activity } from "@/components/feed/feed";
import { Header, type Tab } from "@/components/header";
import { Leads } from "@/components/leads/leads";
import { Proposals } from "@/components/proposals/proposals";
import { Runs } from "@/components/runs/runs";
import { Settings } from "@/components/settings/settings";
import { Toasts } from "@/components/toasts";
import { type Loaded, useCommand } from "@/hooks/command";

// The window: the header over the screen picked in it. Where the monitor stands is loaded once
// here, since the header and several screens show it.
export function App() {
	const [tab, setTab] = useState<Tab>("activity");
	const [status, reloadStatus] = useCommand(api.status);

	return (
		<div className="min-h-screen">
			<Header tab={tab} onTab={setTab} status={status} />
			<Screen tab={tab} status={status} onTab={setTab} onSettingsChanged={reloadStatus} />
			<Toasts />
		</div>
	);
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
	if (tab === "proposals") return <Proposals />;
	if (tab === "leads") return <Leads />;
	if (tab === "runs") return <Runs status={status} />;
	if (tab === "settings") return <Settings status={status} onChanged={onSettingsChanged} />;
	return <Activity status={status} onTab={onTab} />;
}
