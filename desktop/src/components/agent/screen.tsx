import { Agent, type AgentBarProps, type AgentView } from "@xsocial/ui";

import { SOURCE } from "@/components/agent/source";
import { BarActions, BarLead } from "@/components/frame";
import { useBack } from "@/hooks/frame";

// The Agent screen: the Xsocial agent (@xsocial/ui) as a whole page, Linear-style. A new chat
// opens with a heading, the box to write in and examples in the middle of the page; a chat's
// messages sit in a centred column over the box, at the foot. The panel's bar names the chat,
// dropping down the earlier chats, and holds New chat.
//
//   Agent › (New chat ▾)                                       ✎
//   ────────────────────────────────────────────────────────────
//                     What should we get done?
//               ┌──────────────────────────────┐
//               │ Reply…                     ↑ │
//               └──────────────────────────────┘
//               [Catch up…] [Review…] [Write notes…]
//
// It fills the panel's scroller (frame.tsx) rather than scrolling in it, so the box stays at the
// foot and only the messages scroll. Which chat shows is the window's (`view`, app.tsx), so the
// screen reopens on it.
export function AgentScreen({
	view,
	onChange,
}: {
	view: AgentView;
	onChange: (view: AgentView) => void;
}) {
	return (
		<div className="flex h-full flex-col">
			<Agent source={SOURCE} view={view} onChange={onChange} layout="page" Bar={Bar} />
		</div>
	);
}

// The agent's header, in the panel's bar: "Agent" opening a new chat, the chat picker after it
// ("Agent › New chat ▾"), and New chat at the bar's right end.
function Bar({ picker, actions, onNew }: AgentBarProps) {
	useBack(onNew);
	return (
		<>
			<BarLead>{picker}</BarLead>
			<BarActions>{actions}</BarActions>
		</>
	);
}
