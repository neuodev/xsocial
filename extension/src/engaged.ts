import { type ByHand, type Reaction, safe } from "@xsocial/common";
import { z } from "zod";

import type { Captured } from "@/network";

// What the user does on LinkedIn by hand, read from LinkedIn's own requests as the service
// worker records them (network.ts), so the app records it as an engagement on the lead's post
// or comment without the user saying so.
//
// LinkedIn's web app sends each action as a "server request" to one address, named by its
// `sduiid`, with a JSON body, and answers in React's streaming format, one `index:JSON` per line:
//
//   POST https://www.linkedin.com/flagship-web/rsc-action/actions/server-request
//          ?sduiid=com.linkedin.sdui.reactions.create&parentSpanId=…
//   body: { "requestId": "com.linkedin.sdui.reactions.create",
//           "requestedArguments": { "payload": {
//             "threadUrn": { "threadUrnActivityThreadUrn": {
//               "activityUrn": { "activityId": "7515743575968473088" } } },
//             "reactionType": "ReactionType_LIKE", "reactionSource": "Update" }, … }, … }
//   answer: 1:[]
//           0:{"states":[],"response":{"errors":[],…},…}
//
// Every action names what it is on by its `threadUrn`: a post, or a comment (to reply to it):
//
//   { "threadUrnActivityThreadUrn": { "activityUrn": { "activityId": "7515389700782817280" } } }
//   { "threadUrnCommentThreadUrn": { "commentUrn": { "commentId": "7516091798717480963",
//                                                    "thread": "urn:li:activity:7515389700782817280" } } }
//
// | sduiid                                   | on        | read as                              |
// | ---------------------------------------- | --------- | ------------------------------------ |
// | com.linkedin.sdui.reactions.create       | a post    | a reaction                           |
// | com.linkedin.sdui.reactions.update       | a post    | a reaction, in place of the one before |
// | com.linkedin.sdui.reactions.delete       | a post    | the reaction taken back              |
// | com.linkedin.sdui.comments.createComment | a post    | a comment, its text in `states`      |
// | com.linkedin.sdui.comments.createComment | a comment | a reply, its text in `states`        |
// | com.linkedin.sdui.requests.sharing.CreatePost | a post, in `states` | a repost, when the share box reposts |
// | anything else, or a reaction to a comment |          | nothing                              |
//
// Commenting is two requests: `…requests.comments.courtesyReminder` first, which carries the
// text too but only checks it (LinkedIn may ask the user to reconsider, and they may cancel),
// then, when it passes, `…comments.createComment`, which posts it. Only the second counts. Its
// body asks for the comment box's state, which the page sends along in `states`, and its answer
// shows the comment it made by its URN:
//
//   body:   { "requestedArguments": { "payload": { "threadUrn": { … } } },
//             "states": [{ "key": "commentBoxText-CgsI…FEED_DETAIL",
//                          "value": "Mystery solved ya Ahmed 😄", … }], … }
//   answer: …"componentKey":"replaceableComment_urn:li:comment:(activity:7515389700782817280,
//             7516091798717480963)"…
//
// Reposting with your thoughts goes through the share box, whose `CreatePost` also publishes
// the user's own posts. Its payload only points at the box's states, so what it does is read
// from those: the box's mode, and the post it reposts. Its text, the user's thoughts, is not
// kept, as the app has nowhere for it. A repost scheduled for later is not counted: it is not on
// LinkedIn yet, and may never be.
//
//   body:   { "states": [{ "key": "ShareBoxshareBoxMode", "value": "Repost", … },
//                        { "key": "ShareBoxrepostingThreadUrnBinding",
//                          "value": "urn:li:activity:7515652733564084224", … },
//                        { "key": "ShareBoxscheduledPublishTime",
//                          "value": { "type": "bigint", "value": "0" }, … }, …], … }
//
// The service worker reads requests through chrome.webRequest (network.ts), which gives what
// was sent and the status, but never LinkedIn's answer. So an action counts on its 2xx status
// alone, and a comment's URN, which only the answer shows, is null. Should an answer ever be
// given, it is still read: one with errors is not counted, and a comment's URN is taken from it.
//
// Not handled yet: the plain one-click repost ("Repost", not "Repost with your thoughts"), which
// sends its own request. It gets a reader here once that request is recorded; until then the
// user marks such a repost done in the panel themselves.

// What the user made on a lead's post or comment, which LinkedIn calls `linkedinId`: the post's
// activity id, or the comment's id (activities.rs in the app, `with_linkedin_id`).
export type Engaged = { kind: "post" | "comment"; linkedinId: string; made: ByHand };

const SERVER_REQUEST = "/flagship-web/rsc-action/actions/server-request";

// LinkedIn's names for its reactions, as its requests send them, and ours (the names it shows).
const REACTIONS = new Map<string, Reaction>([
	["ReactionType_LIKE", "like"],
	["ReactionType_PRAISE", "celebrate"],
	["ReactionType_APPRECIATION", "support"],
	["ReactionType_EMPATHY", "love"],
	["ReactionType_INTEREST", "insightful"],
	["ReactionType_ENTERTAINMENT", "funny"],
]);

// LinkedIn's payloads, reduced to the fields read here. `z.object`, not strict: LinkedIn adds
// fields to its own requests and answers at will, and a strict schema would then miss every
// action. Unknown fields are dropped, never trusted.
const Id = z.string().regex(/^\d+$/);

// A thread that is a post, named by its activity or by its share (a "ugcPost"), and one that is
// a comment. Which of a post's two ids LinkedIn sends depends on the post; the app finds a post
// by either (activities.rs, `with_linkedin_id`):
//
//   { "threadUrnActivityThreadUrn": { "activityUrn": { "activityId": "7515992340226887680" } } }
//   { "threadUrnUgcPostThreadUrn": { "userGeneratedContentPostUrn":
//                                      { "userGeneratedContentId": "7514314028903628801" } } }
const PostThread = z.object({
	threadUrnActivityThreadUrn: z.object({ activityUrn: z.object({ activityId: Id }) }),
});
const UgcPostThread = z.object({
	threadUrnUgcPostThreadUrn: z.object({
		userGeneratedContentPostUrn: z.object({ userGeneratedContentId: Id }),
	}),
});
const CommentThread = z.object({
	threadUrnCommentThreadUrn: z.object({ commentUrn: z.object({ commentId: Id }) }),
});
type Thread =
	| z.infer<typeof PostThread>
	| z.infer<typeof UgcPostThread>
	| z.infer<typeof CommentThread>;

const AnyPostThread = z.union([PostThread, UgcPostThread]);

const ReactionBody = z.object({
	requestedArguments: z.object({
		payload: z.object({ threadUrn: AnyPostThread, reactionType: z.string() }),
	}),
});

// The page's states a request sends along, each a key and its value.
const States = z.array(z.object({ key: z.string(), value: z.unknown() }));

// What a comment is on: its thread, in the payload itself, or, as LinkedIn sends it since
// October 2026, in the payload's `collection`:
//
//   { "payload": { "threadUrn": { … } } }
//   { "payload": { "optimisticKey": "…", "collection": { "updateKey": { … }, "threadUrn": { … } } } }
const AnyThread = z.union([PostThread, UgcPostThread, CommentThread]);
const CommentPayload = z.union([
	z.object({ threadUrn: AnyThread }),
	z.object({ collection: z.object({ threadUrn: AnyThread }) }),
]);

const CommentBody = z.object({
	requestedArguments: z.object({ payload: CommentPayload }),
	states: States,
});

// The thread a comment's payload names, wherever it is.
function threadOf(payload: z.infer<typeof CommentPayload>): Thread {
	if ("threadUrn" in payload) return payload.threadUrn;
	return payload.collection.threadUrn;
}

const ShareBody = z.object({ states: States });

// The share box's states read for a repost: its mode, "Repost" when it reposts a post, that
// post's URN, and when it is to be published, 0 for now.
const SHARE_MODE = "ShareBoxshareBoxMode";
const REPOSTED_THREAD = "ShareBoxrepostingThreadUrnBinding";
const SCHEDULED_AT = "ShareBoxscheduledPublishTime";

// When a share is scheduled for, as the box sends it: a 64-bit integer, as a string.
const ScheduledAt = z.object({ value: z.string() });

// A post's URN, and its activity id: "urn:li:activity:7515652733564084224" → "7515652733564084224".
const ActivityUrn = z.string().regex(/^urn:li:activity:\d+$/);

// The comment box's text among a request's states, by its key's prefix; the rest of the key
// names the box ("commentBoxText-CgsI…FEED_DETAIL").
const COMMENT_TEXT = "commentBoxText-";

// A comment the answer shows, by its URN, and the comment's own id. A comment is named by the
// post it is on as LinkedIn names that post's thread: its activity, or its ugcPost for a post
// shared that way ("urn:li:comment:(ugcPost:7514739564368855040,7515415479541428225)").
const SHOWN_COMMENT = /replaceableComment_(urn:li:comment:\((?:activity|ugcPost):\d+,(\d+)\))/g;

const Answer = z.object({ response: z.object({ errors: z.array(z.unknown()) }) });

// Each action's reader, by its `sduiid`: what the user made, from the request's body and
// LinkedIn's answer (null when Chrome did not keep it), or null when the body is not what it
// expects.
type Reader = (body: unknown, answer: string | null) => Engaged | null;

const READERS = new Map<string, Reader>([
	["com.linkedin.sdui.reactions.create", reaction],
	["com.linkedin.sdui.reactions.update", reaction],
	["com.linkedin.sdui.reactions.delete", unreaction],
	["com.linkedin.sdui.comments.createComment", comment],
	["com.linkedin.sdui.requests.sharing.CreatePost", repost],
]);

// What the user made, if `request` is one of LinkedIn's actions on a post or comment and
// LinkedIn accepted it; null for every other request (most of them), a refused one, or one
// whose body no longer reads as expected.
//
//   the like above, answered with no errors      → { kind: "post", linkedinId: "7515743575968473088",
//                                                     made: { part: "reaction", reaction: "like" } }
//   the same, answered 200 but its answer gone   → the same
//   the same, answered 500, or with an error     → null
//   GET …/voyager/api/feed/updates               → null
export function engagedIn(request: Captured): Engaged | null {
	if (request.method !== "POST" || request.status < 200 || request.status >= 300) return null;
	const sduiId = sduiIdOf(request.url);
	if (sduiId === null) return null;
	const read = READERS.get(sduiId);
	const raw = request.requestBody;
	if (!read || raw === null) return null;
	if (request.responseBody !== null && !accepted(request.responseBody)) return null;
	const body = safe(() => JSON.parse(raw));
	if (body.errored()) return null;
	return read(body.unwrap(), request.responseBody);
}

// The action a server request names, or null for any other address.
//
//   "https://www.linkedin.com/flagship-web/rsc-action/actions/server-request?sduiid=x&p=1" → "x"
//   "https://www.linkedin.com/voyager/api/feed/updates"                                   → null
export function sduiIdOf(url: string): string | null {
	const parsed = safe(() => new URL(url));
	if (parsed.errored()) return null;
	const { hostname, pathname, searchParams } = parsed.unwrap();
	if (!hostname.endsWith("linkedin.com") || pathname !== SERVER_REQUEST) return null;
	return searchParams.get("sduiid");
}

// Whether LinkedIn's streamed answer reports the action done: its `0:` line has a response
// with no errors.
//
//   "1:[]\n0:{\"response\":{\"errors\":[]}}"                → true
//   "0:{\"response\":{\"errors\":[{\"message\":\"…\"}]}}"   → false
//   "<html>…"                                             → false
export function accepted(answer: string): boolean {
	const line = answer.split("\n").find((each) => each.startsWith("0:"));
	if (line === undefined) return false;
	const json = safe(() => JSON.parse(line.slice("0:".length)));
	if (json.errored()) return false;
	const parsed = Answer.safeParse(json.unwrap());
	return parsed.success && parsed.data.response.errors.length === 0;
}

// The URN of the comment LinkedIn's answer shows as just made: the first one it shows that is
// not `except`, the comment replied to, which a reply's answer may show too; null when it shows
// none.
//
//   "…replaceableComment_urn:li:comment:(activity:7515,7516)…", except null
//     → "urn:li:comment:(activity:7515,7516)"
//   "…replaceableComment_urn:li:comment:(activity:7515,7516)…", except "7516" → null
//   "…replaceableComment_urn:li:comment:(ugcPost:7514,7516)…", except null
//     → "urn:li:comment:(ugcPost:7514,7516)"
export function madeCommentUrn(answer: string, except: string | null): string | null {
	for (const [, urn, id] of answer.matchAll(SHOWN_COMMENT)) {
		if (urn !== undefined && id !== except) return urn;
	}
	return null;
}

// A reaction to a post, with one of LinkedIn's six reactions; null for one it does not name
// (a new kind of reaction), which the app has no name for either, and for a reaction to a
// comment, which no proposal plans.
function reaction(body: unknown): Engaged | null {
	const parsed = ReactionBody.safeParse(body);
	if (!parsed.success) return null;
	const { threadUrn, reactionType } = parsed.data.requestedArguments.payload;
	const reacted = REACTIONS.get(reactionType);
	if (reacted === undefined) return null;
	return { ...on(threadUrn), made: { part: "reaction", reaction: reacted } };
}

// A reaction to a post taken back, whichever it was.
function unreaction(body: unknown): Engaged | null {
	const parsed = ReactionBody.safeParse(body);
	if (!parsed.success) return null;
	return { ...on(parsed.data.requestedArguments.payload.threadUrn), made: { part: "unreaction" } };
}

// A comment on a post, or a reply to a comment, with the text the user wrote, as LinkedIn
// showed it in the box, and its URN when the answer shows it; null when the body carries no
// text (a comment of only an image, which the app has no words for).
function comment(body: unknown, answer: string | null): Engaged | null {
	const parsed = CommentBody.safeParse(body);
	if (!parsed.success) return null;
	const text = parsed.data.states
		.filter((state) => state.key.startsWith(COMMENT_TEXT))
		.map((state) => state.value)
		.find((value) => typeof value === "string" && value.trim() !== "");
	if (typeof text !== "string") return null;
	const target = on(threadOf(parsed.data.requestedArguments.payload));
	const replyingTo = target.kind === "comment" ? target.linkedinId : null;
	const urn = answer === null ? null : madeCommentUrn(answer, replyingTo);
	return { ...target, made: { part: "comment", text, urn } };
}

// A post reposted through the share box with the user's thoughts; null when the box published
// anything else (the user's own post), names no post it reposts, or schedules the repost for
// later. The repost's own URN is not read: the answer that would show it is seldom kept.
//
//   states [{ key: "ShareBoxshareBoxMode", value: "Repost" },
//           { key: "ShareBoxrepostingThreadUrnBinding", value: "urn:li:activity:7515" },
//           { key: "ShareBoxscheduledPublishTime", value: { type: "bigint", value: "0" } }]
//     → { kind: "post", linkedinId: "7515", made: { part: "repost", urn: null } }
//   the same, scheduledPublishTime "1791000000000"           → null
//   states [{ key: "ShareBoxshareBoxMode", value: "Create" }, …] → null
function repost(body: unknown): Engaged | null {
	const parsed = ShareBody.safeParse(body);
	if (!parsed.success) return null;
	const states = new Map(parsed.data.states.map((state) => [state.key, state.value]));
	if (states.get(SHARE_MODE) !== "Repost") return null;
	if (isScheduled(states.get(SCHEDULED_AT))) return null;
	const thread = ActivityUrn.safeParse(states.get(REPOSTED_THREAD));
	if (!thread.success) return null;
	const linkedinId = thread.data.slice("urn:li:activity:".length);
	return { kind: "post", linkedinId, made: { part: "repost", urn: null } };
}

// Whether the share box schedules its post for later, from its scheduled time: not when the box
// sends none, or 0; scheduled for any other time, and when the time no longer reads as expected,
// as a repost then cannot be told to be out.
//
//   undefined                                  → false
//   { type: "bigint", value: "0" }             → false
//   { type: "bigint", value: "1791000000000" } → true
//   "tomorrow"                                 → true
function isScheduled(scheduledAt: unknown): boolean {
	if (scheduledAt === undefined) return false;
	const parsed = ScheduledAt.safeParse(scheduledAt);
	return !parsed.success || parsed.data.value !== "0";
}

// What a thread is: a post, by its activity id or its share's, or a comment, by its own id.
//
//   { threadUrnActivityThreadUrn: { activityUrn: { activityId: "7515" } } }
//     → { kind: "post", linkedinId: "7515" }
//   { threadUrnUgcPostThreadUrn: { userGeneratedContentPostUrn: { userGeneratedContentId: "7514" } } }
//     → { kind: "post", linkedinId: "7514" }
//   { threadUrnCommentThreadUrn: { commentUrn: { commentId: "7516" } } }
//     → { kind: "comment", linkedinId: "7516" }
function on(thread: Thread): Omit<Engaged, "made"> {
	if ("threadUrnActivityThreadUrn" in thread) {
		return { kind: "post", linkedinId: thread.threadUrnActivityThreadUrn.activityUrn.activityId };
	}
	if ("threadUrnUgcPostThreadUrn" in thread) {
		const urn = thread.threadUrnUgcPostThreadUrn.userGeneratedContentPostUrn;
		return { kind: "post", linkedinId: urn.userGeneratedContentId };
	}
	return { kind: "comment", linkedinId: thread.threadUrnCommentThreadUrn.commentUrn.commentId };
}

// Whether a server request is one of the actions read here: one whose body does not read as
// expected is then worth telling about (record.ts logs it), as LinkedIn may have changed it.
//
//   "com.linkedin.sdui.reactions.create"                  → true
//   "com.linkedin.sdui.search.requests.searchHomeRequestAction" → false
export function isAction(sduiId: string): boolean {
	return READERS.has(sduiId);
}
