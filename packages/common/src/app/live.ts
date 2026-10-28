import { z } from "zod";

// Live editing's messages (docs/live.md), mirroring core's `live` (packages/core/src/live.rs):
// what a window's editor says through the app to the org's object (`Said`), and what the object
// tells it back (`Told`), which the app re-emits as `monitor-live` and `monitor-presence`.

// The kinds of item a room is of (`Kind` in core, kept in step), by the screen each is edited on.
// Comments and the agent's chat are written alone.
//
// | kind              | screen                                     | what its room holds                   |
// | ----------------- | ------------------------------------------ | ------------------------------------- |
// | `publication`     | the drafts composer (Drafts, Scheduled)    | a draft's text, first comment, channels |
// | `idea`            | an idea's page                             | its text, tags, refs                  |
// | `issue`           | an issue's page                            | its title, description, attributes    |
// | `project`         | a project's page                           | its name, summary, description, …     |
// | `ref`             | a ref's peek                               | its note                              |
// | `org-strategy`    | Strategy, the org's (id: the org's)        | the org's strategy draft              |
// | `member-strategy` | Strategy, a member's own (id: theirs)      | their strategy draft                  |
// | `skill`           | Settings › Skills                          | an org skill's SKILL.md               |
// | `lead`            | a lead's profile                           | the team's notes on them              |
// | `proposal`        | the review's composer                      | an activity's suggested engagement    |
//
// A draft is a publication: Publora's post, drafted or scheduled, one record either way.
export const LIVE_KINDS = [
	"publication",
	"idea",
	"issue",
	"project",
	"ref",
	"org-strategy",
	"member-strategy",
	"skill",
	"lead",
	"proposal",
] as const;

// An item open, a room: `{ kind: "idea", id: "i1" }`.
export const LiveItemSchema = z.strictObject({ kind: z.enum(LIVE_KINDS), id: z.string() });
export type LiveItem = z.infer<typeof LiveItemSchema>;

// A member with an item open, for their avatar on it: `Presence` in core.
export const PresenceSchema = z.strictObject({
	member: z.string(),
	email: z.string(),
	item: LiveItemSchema,
});
export type Presence = z.infer<typeof PresenceSchema>;

// What the window says (`Said` in core), its Yjs bytes base64: opening an item, closing it, an
// update to it, the member's cursor, and the keeper's compaction of the log up to a place.
export type Said =
	| { type: "open"; item: LiveItem }
	| { type: "close" }
	| { type: "update"; data: string }
	| { type: "awareness"; data: string }
	| { type: "compact"; data: string; upTo: number };

// What a room tells the window (`Told` in core, but presence, which comes on its own event):
// the answer to opening it, another member's update (at its log place) or cursor, and that this
// window keeps it now.
export const ToldSchema = z.discriminatedUnion("type", [
	z.strictObject({
		type: z.literal("opened"),
		item: LiveItemSchema,
		keeper: z.boolean(),
		updates: z.array(z.string()),
		seq: z.number(),
	}),
	z.strictObject({
		type: z.literal("update"),
		item: LiveItemSchema,
		data: z.string(),
		seq: z.number(),
	}),
	z.strictObject({ type: z.literal("awareness"), item: LiveItemSchema, data: z.string() }),
	z.strictObject({ type: z.literal("keeper"), item: LiveItemSchema }),
]);
export type Told = z.infer<typeof ToldSchema>;
