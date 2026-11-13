import type { Reaction } from "@/app/enums";
import type { Proposal } from "@/app/proposals";

// What the user composes from a proposal and schedules (the desktop window's composer, the
// extension's card), the rules both share so they never disagree.

// The engagement the user chose for an activity, for the app to send through Publora: the
// reaction to give the post (null for none) and whether to repost it, a post only, and the
// comment or reply (null for none). Mirrors `Engage` in src-tauri/src/state.rs, which
// schedule_engagement takes:
//
//   { reaction: "celebrate", repost: false, comment: "Congrats, Jane!" }
//   { reaction: null, repost: false, comment: "Thank you!" }
export type Engage = { reaction: Reaction | null; repost: boolean; comment: string | null };

// The engagement the user is composing for an activity, as a composer holds it: the reaction to
// give the post and whether to repost it (a post only), and the comment as it stands in the
// editor, empty for none.
export type Draft = { reaction: Reaction | null; repost: boolean; comment: string };

// What a composer starts from: what Xsocial suggests, as the user would most likely send it.
// A post gets the suggested reaction, the repost when suggested, and Xsocial's pick when it
// suggests commenting; a reply, Xsocial's pick. A proposal written before Xsocial suggested
// anything starts with nothing but its pick.
//
// | proposal                                         | draft                                |
// | ------------------------------------------------ | ------------------------------------ |
// | post: celebrate, then none                       | celebrate, no repost, ""             |
// | post: like, then repost                          | like, repost, ""                     |
// | post: insightful, then comment (pick "Agreed.")  | insightful, no repost, "Agreed."     |
// | reply (pick "Thank you!")                        | none, no repost, "Thank you!"        |
export function suggested(proposal: Proposal): Draft {
	const pick = proposal.choices.find((choice) => choice.pick);
	const comment = pick === undefined ? "" : pick.text;
	const { suggestion } = proposal;
	if (proposal.kind === "reply") return { reaction: null, repost: false, comment };
	if (suggestion === null) return { reaction: null, repost: false, comment };
	return {
		reaction: suggestion.reaction,
		repost: suggestion.action === "repost",
		comment: suggestion.action === "comment" ? comment : "",
	};
}

// What the draft sends, for the app to schedule: an editor left empty (or only spaces) sends no
// comment.
//
//   { reaction: "like", repost: false, comment: "  " }   → { …, comment: null }
//   { reaction: null, repost: false, comment: "Thanks!" } → { …, comment: "Thanks!" }
export function engageOf(draft: Draft): Engage {
	const comment = draft.comment.trim() === "" ? null : draft.comment;
	return { reaction: draft.reaction, repost: draft.repost, comment };
}

// Whether the draft sends nothing at all, so there is nothing to schedule.
export function isEmpty(draft: Draft): boolean {
	return draft.reaction === null && !draft.repost && draft.comment.trim() === "";
}

/**
 * One part of an engagement, as a schedule sends it (`Schedule`'s own fields of its part): a
 * reaction, the repost, or a comment's words.
 */
export type Part =
	| { part: "reaction"; reaction: Reaction }
	| { part: "repost" }
	| { part: "comment"; text: string };

/**
 * The parts `engage` sends, in the order the app schedules them (the reaction, the repost, then
 * the comment, trimmed: core's `Engage::contents`), for a composer to show them queued at once,
 * before the app answers with their times.
 *
 *   { like, repost, " Nice! " }        → [reaction like, repost, comment "Nice!"]
 *   { no reaction, no repost, "Hi" }   → [comment "Hi"]
 *   { no reaction, no repost, none }   → []
 */
export function partsOf(engage: Engage): Part[] {
	const reaction: Part[] = engage.reaction === null ? [] : [reactionPart(engage.reaction)];
	const repost: Part[] = engage.repost ? [{ part: "repost" }] : [];
	return [...reaction, ...repost, ...commentPart(engage.comment)];
}

/** The reaction `reaction` as a part. */
function reactionPart(reaction: Reaction): Part {
	return { part: "reaction", reaction };
}

/** The comment as a part, trimmed; none for no comment, or only spaces. */
function commentPart(comment: string | null): Part[] {
	if (comment === null || comment.trim() === "") return [];
	return [{ part: "comment", text: comment.trim() }];
}
