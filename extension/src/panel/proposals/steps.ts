import type { Choice, Proposal, Reaction } from "@xsocial/common";

// What a proposal asks the user to do by hand on LinkedIn, in the order to do it, each marked
// done once the app has it recorded (by Publora, or by hand):
//
//   react    the reaction to give the lead's post
//   repost   repost it to the user's own network
//   comment  one of Claude's comments on the post
//   reply    one of Claude's replies to the lead's comment
export type Step =
	| { kind: "react"; reaction: Reaction; done: boolean }
	| { kind: "repost"; done: boolean }
	| { kind: "comment"; choices: Choice[]; done: boolean }
	| { kind: "reply"; choices: Choice[]; done: boolean };

// The steps of a proposal. A post gets the reaction it will give (the plan, as the user left
// it, else Claude's suggestion), a repost when planned, and a comment while it has choices; a
// reply is only its reply.
//
// | proposal                                  | steps                     |
// | ----------------------------------------- | ------------------------- |
// | post, like planned, no repost, 3 choices  | react like, comment       |
// | post, celebrate, repost, no choices       | react celebrate, repost   |
// | post, like given already, no choices      | react like (done)         |
// | reply, 3 choices                          | reply                     |
// | post written before suggestions, no plan  | comment (if choices)      |
export function steps(proposal: Proposal): Step[] {
	if (proposal.kind === "reply") {
		return [{ kind: "reply", choices: proposal.choices, done: proposal.publishedAt !== null }];
	}
	return [react(proposal), repost(proposal), comment(proposal)].filter((step) => step !== null);
}

function react(proposal: Proposal): Step | null {
	const reaction = proposal.plannedReaction ?? proposal.suggestion?.reaction;
	if (reaction === undefined) return null;
	return { kind: "react", reaction, done: proposal.reaction !== null };
}

function repost(proposal: Proposal): Step | null {
	if (!proposal.plannedRepost) return null;
	return { kind: "repost", done: proposal.repostedAt !== null };
}

function comment(proposal: Proposal): Step | null {
	if (proposal.choices.length === 0) return null;
	return { kind: "comment", choices: proposal.choices, done: proposal.publishedAt !== null };
}
