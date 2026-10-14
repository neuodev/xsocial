import type { ActivityCard, Choice, Engagement, Proposal, Reaction } from "@xsocial/common";

// What Claude's proposal asks the user to do by hand on LinkedIn, in the order to do it, each
// marked done once an engagement of its part is recorded (made through Publora, seen by the
// extension, or marked by hand):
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

// The steps of an activity's proposal: for a post, the reaction Xsocial suggests, a repost when
// it suggests one, and a comment while Claude wrote choices; for a lead's comment, only the
// reply. None while Claude has proposed nothing, or is still writing.
//
// | proposal                                     | engagements          | steps                         |
// | -------------------------------------------- | -------------------- | ----------------------------- |
// | post, like and comment, 3 choices            | none                 | react like, comment           |
// | post, celebrate and repost, no choices       | a like               | react celebrate (done), repost |
// | post, like, a like taken back                | the like, undone     | react like                    |
// | post written before suggestions, 3 choices   | a comment            | comment (done)                |
// | reply, 3 choices                             | a comment            | reply (done)                  |
// | still writing, or none                       | any                  | none                          |
export function steps(card: ActivityCard): Step[] {
	const { proposal, engagements } = card;
	if (proposal === null || proposal.status !== "written") return [];
	const commented = engagements.some((engagement) => engagement.part === "comment");
	if (proposal.kind === "reply") {
		return [{ kind: "reply", choices: proposal.choices, done: commented }];
	}
	return [
		react(proposal, engagements),
		repost(proposal, engagements),
		comment(proposal, commented),
	].filter((step) => step !== null);
}

// Done by any reaction that still stands: the user may well pick another than the one suggested.
function react(proposal: Proposal, engagements: Engagement[]): Step | null {
	if (proposal.suggestion === null) return null;
	const done = engagements.some(
		(engagement) => engagement.part === "reaction" && engagement.undoneAt === null,
	);
	return { kind: "react", reaction: proposal.suggestion.reaction, done };
}

function repost(proposal: Proposal, engagements: Engagement[]): Step | null {
	if (proposal.suggestion?.action !== "repost") return null;
	const done = engagements.some((engagement) => engagement.part === "repost");
	return { kind: "repost", done };
}

function comment(proposal: Proposal, commented: boolean): Step | null {
	if (proposal.choices.length === 0) return null;
	return { kind: "comment", choices: proposal.choices, done: commented };
}
