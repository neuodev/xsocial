import {
	AgentIcon,
	IconButton,
	plainOf,
	type Reference,
	referencing,
	titleOf,
	useAgent,
} from "@xsocial/ui";

import type { Idea, Publication } from "@/api";

// A content screen's way to the Xsocial agent, about what it shows: its pointer as an icon
// button, named in its tooltip, which opens the agent's panel on a new chat with `draft` in the
// message box for the user to finish and send, after what it is about (`about`, an idea or a
// post) as its chip in the text, never as an id. The app reads it again as the message is sent
// and keeps that snapshot with it, which the agent is given in full. Without a draft (a post not
// made yet), it waits, its tooltip saying why.
//
//   (➤)   ← hovered: "Ask the agent" / "Revise it, shorten it, add a hook…"
//   → the box: [✎ Hiring is a team sport.] Let's work on this draft.
export function AskAgent({
	hint,
	draft,
	about = null,
	waiting = "Write something and pick a channel first.",
}: {
	// What the agent can do here, under "Ask the agent" in the tooltip.
	hint: string;
	// What the chat starts with; null while there is nothing to ask about yet.
	draft: string | null;
	// What the chat is about; none for a question about nothing in particular (Insights).
	about?: Reference | null;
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
				if (draft !== null) ask({ draft: draftOf(draft, about), proposalId: null });
			}}
		/>
	);
}

function hintOf(hint: string, draft: string | null, waiting: string): string {
	if (draft === null) return waiting;
	return hint;
}

// The box's draft: what to ask, after what it is about when it is about something.
function draftOf(draft: string, about: Reference | null): string {
	if (about === null) return draft;
	return referencing(about, draft);
}

// An idea as its chip names it: its first line, read as plain text.
//
//   "# Why we hire slowly\n…"  → "Why we hire slowly"
//   "![team.png](asset:a1)"    → "Untitled idea"
export function ideaReference(idea: Idea): Reference {
	return { kind: "idea", id: idea.id, title: titleOf(plainOf(idea.body), "Untitled idea") };
}

// A post as its chip names it: its first line.
//
//   "Hiring is a team sport.\n\nAnd…"  → "Hiring is a team sport."
//   ""                                 → "Untitled post"
export function postReference(publication: Publication): Reference {
	return {
		kind: "publication",
		id: publication.id,
		title: titleOf(publication.content, "Untitled post"),
	};
}
