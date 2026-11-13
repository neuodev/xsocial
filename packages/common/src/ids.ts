import { z } from "zod";

/**
 * Every id, branded by its kind (AGENTS.md, TypeScript): a distinct type, so a `LeadId` cannot be
 * passed where an `IdeaId` is expected, nor any plain string, and the only way to one from a
 * string is through its schema, which checks it once where it enters (an answer, a row, an
 * event). The app and the API make each a UUID v4 (`db.rs`'s `new_id`, the API's `random.rs`).
 *
 *   LeadIdSchema.parse("6f1c…-4…")  → a LeadId
 *   LeadIdSchema.parse("jane")      → throws: not a UUID
 *
 * Kinds are added as code comes to read them; a new one follows the same two lines.
 */

/** A member of Xsocial, across their orgs. */
export const UserIdSchema = z.uuid().brand("UserId");
export const OrgIdSchema = z.uuid().brand("OrgId");
/** A device signed in to an account. */
export const SessionIdSchema = z.uuid().brand("SessionId");
export const InvitationIdSchema = z.uuid().brand("InvitationId");

/** A LinkedIn profile the org follows. */
export const LeadIdSchema = z.uuid().brand("LeadId");
/** What the user taught Claude about engaging with a lead. */
export const NoteIdSchema = z.uuid().brand("NoteId");
/** A lead's post, comment or reaction, collected once. */
export const ActivityIdSchema = z.uuid().brand("ActivityId");
/** What Claude suggested for an activity. */
export const ProposalIdSchema = z.uuid().brand("ProposalId");
/** One part of an engagement the app sends through Publora. */
export const ScheduleIdSchema = z.uuid().brand("ScheduleId");
/** One monitor run. */
export const RunIdSchema = z.uuid().brand("RunId");

export const IdeaIdSchema = z.uuid().brand("IdeaId");
/** A lane of the Ideas board. */
export const IdeaGroupIdSchema = z.uuid().brand("IdeaGroupId");
/** A tag of the org's content: ideas, refs, assets, posts. */
export const ContentTagIdSchema = z.uuid().brand("ContentTagId");
/** Something the org saved to learn from for its own posts. */
export const RefIdSchema = z.uuid().brand("RefId");
/** A file of the org's library. */
export const AssetIdSchema = z.uuid().brand("AssetId");

export const IssueIdSchema = z.uuid().brand("IssueId");
export const IssueLabelIdSchema = z.uuid().brand("IssueLabelId");
export const ProjectIdSchema = z.uuid().brand("ProjectId");
/** A GitHub repository the agent reads. */
export const RepositoryIdSchema = z.uuid().brand("RepositoryId");
/** A chat with the agent. */
export const ChatIdSchema = z.uuid().brand("ChatId");

export type UserId = z.infer<typeof UserIdSchema>;
export type OrgId = z.infer<typeof OrgIdSchema>;
export type SessionId = z.infer<typeof SessionIdSchema>;
export type InvitationId = z.infer<typeof InvitationIdSchema>;
export type LeadId = z.infer<typeof LeadIdSchema>;
export type NoteId = z.infer<typeof NoteIdSchema>;
export type ActivityId = z.infer<typeof ActivityIdSchema>;
export type ProposalId = z.infer<typeof ProposalIdSchema>;
export type ScheduleId = z.infer<typeof ScheduleIdSchema>;
export type RunId = z.infer<typeof RunIdSchema>;
export type IdeaId = z.infer<typeof IdeaIdSchema>;
export type IdeaGroupId = z.infer<typeof IdeaGroupIdSchema>;
export type ContentTagId = z.infer<typeof ContentTagIdSchema>;
export type RefId = z.infer<typeof RefIdSchema>;
export type AssetId = z.infer<typeof AssetIdSchema>;
export type IssueId = z.infer<typeof IssueIdSchema>;
export type IssueLabelId = z.infer<typeof IssueLabelIdSchema>;
export type ProjectId = z.infer<typeof ProjectIdSchema>;
export type RepositoryId = z.infer<typeof RepositoryIdSchema>;
export type ChatId = z.infer<typeof ChatIdSchema>;
