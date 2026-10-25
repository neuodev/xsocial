import type { Activity, Proposal } from "@xsocial/common";
import { createContext, type Dispatch, type SetStateAction, useCallback, useContext } from "react";

import type { AgentState } from "@/agent/panel";
import { markerOf, type Reference } from "@/agent/reference";

// What to open the agent's panel with: a draft for the message box, and the proposal the message
// is about, shown as its card above it and given to the agent in full. An idea or a post it is
// about goes in the draft itself, as a reference (`referencing`), which the app reads as it
// stands when the message is sent. Neither for a question about nothing in particular.
export type AskRequest = {
	draft: string;
	proposalId: string | null;
};

// A draft starting with what it is about, as its chip, then what to ask of it.
//
//   { idea, i1, "Why we hire slowly" }, "Let's draft a post from this idea."
//       → "@[Why we hire slowly](idea:i1) Let's draft a post from this idea."
//       → shown as "[💡 Why we hire slowly] Let's draft a post from this idea."
export function referencing(reference: Reference, ask: string): string {
	return `${markerOf(reference)} ${ask}`;
}

// Opens the Xsocial agent's panel (`AgentPanel`) from anywhere in the app that holds it: the
// desktop window, or the extension's panel. With a request, it opens on a new chat with the draft
// in the message box and the proposal attached, for the user to edit and send: "Help me improve
// my notes about Jane Doe." Without, it opens on the chat the user was in.
export type Ask = (request?: AskRequest) => void;

export const AgentContext = createContext<Ask | null>(null);

// `ask` from the app's root, which holds the panel; only components inside it can use this.
export function useAgent(): Ask {
	const ask = useContext(AgentContext);
	if (ask === null) throw new Error("useAgent must be used inside the app's AgentContext");
	return ask;
}

// The `ask` for the root that holds the panel's state, to provide as `AgentContext`:
//   const [agent, setAgent] = useState<AgentState>(CLOSED);
//   const ask = useAsk(setAgent);
export function useAsk(setAgent: Dispatch<SetStateAction<AgentState>>): Ask {
	return useCallback(
		(request?: AskRequest) => {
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
		},
		[setAgent],
	);
}

const shortDay = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });

// What "Revise with Xsocial" starts the agent's chat with: one clean line naming the lead (`lead`,
// as the app shows them) and the day of what the proposal answers, nothing quoted from it (a
// quote in another script scrambles the line). The user adds what to change before sending.
//
//   a reply to Mohamed Hatem's comment of 9 Oct → "Let's revise the suggested replies to Mohamed Hatem's comment from Oct 9. "
//   comments on a post with no date             → "Let's revise the suggested comments on Jane Doe's post. "
export function revisionDraft({
	proposal,
	activity,
	lead,
}: {
	proposal: Pick<Proposal, "kind">;
	activity: Pick<Activity, "kind" | "occurredAt">;
	lead: string;
}): string {
	const what = proposal.kind === "comment" ? "suggested comments on" : "suggested replies to";
	const kind = activity.kind === "post" ? "post" : "comment";
	return `Let's revise the ${what} ${lead}'s ${kind}${from(activity.occurredAt)}. `;
}

// " from Oct 9", or nothing when the activity has no date.
function from(ms: number | null): string {
	if (ms === null) return "";
	return ` from ${shortDay.format(ms)}`;
}
