import { z } from "zod";

/**
 * Every id, branded by its kind (AGENTS.md, TypeScript): a distinct type, so a `LeadId` cannot be
 * passed where an `IdeaId` is expected, nor any plain string, and the only way to one from a
 * string is through its schema, where it enters (an answer, a row, an event).
 *
 * Its text is not checked: the app and the API make every id (mostly UUIDs, from `db.rs`'s
 * `new_id` and the API's `random.rs`, but not all: sessions and chats have their own), and a
 * check that turned one down would fail the whole answer it came in. Only an empty one is refused.
 *
 *   LeadIdSchema.parse("6f1c3a2e-…")  → a LeadId
 *   LeadIdSchema.parse("")            → throws: empty
 *
 * Kinds are added as code comes to read them; a new one follows the same two lines.
 */

/** An id's text: never empty. */
const ID = z.string().min(1);

/** A member of Xsocial, across their orgs. */
export const UserIdSchema = ID.brand("UserId");
export const OrgIdSchema = ID.brand("OrgId");
/** A device signed in to an account. */
export const SessionIdSchema = ID.brand("SessionId");
export const InvitationIdSchema = ID.brand("InvitationId");

/** A LinkedIn profile the org follows. */
export const LeadIdSchema = ID.brand("LeadId");
/** What the user taught Claude about engaging with a lead. */
export const NoteIdSchema = ID.brand("NoteId");
/** A LinkedIn company page the org follows, the leads who work there linked to it. */
export const CompanyIdSchema = ID.brand("CompanyId");
/** A tag of the org's leads, or of its companies (apart from its activities' tags). */
export const SubjectTagIdSchema = ID.brand("SubjectTagId");
/** A lead's post, comment or reaction, collected once. */
export const ActivityIdSchema = ID.brand("ActivityId");
/** What Claude suggested for an activity. */
export const ProposalIdSchema = ID.brand("ProposalId");
/** One part of an engagement the app sends through Publora. */
export const ScheduleIdSchema = ID.brand("ScheduleId");
/** One monitor run. */
export const RunIdSchema = ID.brand("RunId");

export const IdeaIdSchema = ID.brand("IdeaId");
/** A lane of the Ideas board. */
export const IdeaGroupIdSchema = ID.brand("IdeaGroupId");
/** A tag of the org's content: ideas, refs, assets, posts. */
export const ContentTagIdSchema = ID.brand("ContentTagId");
/** Something the org saved to learn from for its own posts. */
export const RefIdSchema = ID.brand("RefId");
/** A file of the org's library. */
export const AssetIdSchema = ID.brand("AssetId");
/** A file on its way into the library: a picked file's token, or the window's id for a dropped one. */
export const UploadIdSchema = ID.brand("UploadId");

export const IssueIdSchema = ID.brand("IssueId");
export const IssueLabelIdSchema = ID.brand("IssueLabelId");
export const ProjectIdSchema = ID.brand("ProjectId");
/** A GitHub repository the agent reads. */
export const RepositoryIdSchema = ID.brand("RepositoryId");
/** A chat with the agent. */
export const ChatIdSchema = ID.brand("ChatId");
/** One of the org's Publora keys. */
export const PubloraKeyIdSchema = ID.brand("PubloraKeyId");
/** A social account one of the org's Publora keys reaches, once per org. */
export const PubloraAccountIdSchema = ID.brand("PubloraAccountId");
/** One of the org's advocates, an account chosen to engage on its posts. */
export const AdvocateIdSchema = ID.brand("AdvocateId");
/** One part of a publication's boost: an advocate's like, repost or comment on one post. */
export const BoostPartIdSchema = ID.brand("BoostPartId");

export type UserId = z.infer<typeof UserIdSchema>;
export type OrgId = z.infer<typeof OrgIdSchema>;
export type SessionId = z.infer<typeof SessionIdSchema>;
export type InvitationId = z.infer<typeof InvitationIdSchema>;
export type LeadId = z.infer<typeof LeadIdSchema>;
export type NoteId = z.infer<typeof NoteIdSchema>;
export type CompanyId = z.infer<typeof CompanyIdSchema>;
export type SubjectTagId = z.infer<typeof SubjectTagIdSchema>;
export type ActivityId = z.infer<typeof ActivityIdSchema>;
export type ProposalId = z.infer<typeof ProposalIdSchema>;
export type ScheduleId = z.infer<typeof ScheduleIdSchema>;
export type RunId = z.infer<typeof RunIdSchema>;
export type IdeaId = z.infer<typeof IdeaIdSchema>;
export type IdeaGroupId = z.infer<typeof IdeaGroupIdSchema>;
export type ContentTagId = z.infer<typeof ContentTagIdSchema>;
export type RefId = z.infer<typeof RefIdSchema>;
export type AssetId = z.infer<typeof AssetIdSchema>;
export type UploadId = z.infer<typeof UploadIdSchema>;
export type IssueId = z.infer<typeof IssueIdSchema>;
export type IssueLabelId = z.infer<typeof IssueLabelIdSchema>;
export type ProjectId = z.infer<typeof ProjectIdSchema>;
export type RepositoryId = z.infer<typeof RepositoryIdSchema>;
export type ChatId = z.infer<typeof ChatIdSchema>;
export type PubloraKeyId = z.infer<typeof PubloraKeyIdSchema>;
export type PubloraAccountId = z.infer<typeof PubloraAccountIdSchema>;
export type AdvocateId = z.infer<typeof AdvocateIdSchema>;
export type BoostPartId = z.infer<typeof BoostPartIdSchema>;
