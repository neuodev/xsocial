import { AgentIcon, IconButton, useAgent } from "@xsocial/ui";

// A content screen's way to the Xsocial agent, about what it shows: its pointer as an icon
// button, named in its tooltip, which opens the agent's panel on a new chat with `draft` in the
// message box, for the user to finish and send ("Let's work on the draft I have open (publication
// 507f…). "). The agent finds what the draft names through its tools. Without a draft (a post
// not made yet), it waits, its tooltip saying why.
//
//   (➤)   ← hovered: "Ask the agent" / "Revise it, shorten it, add a hook…"
export function AskAgent({
	hint,
	draft,
	waiting = "Write something and pick a channel first.",
}: {
	// What the agent can do here, under "Ask the agent" in the tooltip.
	hint: string;
	// What the chat starts with; null while there is nothing to ask about yet.
	draft: string | null;
	// Why it waits, in the tooltip, when there is no draft.
	waiting?: string;
}) {
	const ask = useAgent();
	return (
		<IconButton
			label="Ask the agent"
			hint={hintOf(hint, draft, waiting)}
			icon={<AgentIcon className="size-4" />}
			disabled={draft === null}
			onClick={() => {
				if (draft !== null) ask({ draft, proposalId: null });
			}}
		/>
	);
}

function hintOf(hint: string, draft: string | null, waiting: string): string {
	if (draft === null) return waiting;
	return hint;
}
