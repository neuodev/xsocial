import { invoke } from "@tauri-apps/api/core";
import { safeAsync } from "@xsocial/common";
import { z } from "zod";

import { toast } from "@/toasts";

// The native side's commands (src-tauri/src/commands.rs), one function each. Every answer is
// parsed with a strict schema mirroring the Rust struct it comes from, so a field renamed on one
// side fails loudly here instead of rendering as undefined.

// Reactions are no longer collected (src-tauri/src/models/scrapes.rs), so the feed has none.
export const KINDS = ["post", "comment"] as const;
export const RUN_STATUSES = ["running", "succeeded", "partial", "failed"] as const;
// Past runs scraped reactions too, so a run's scrapes can still name that source.
export const SOURCES = ["posts", "comments", "reactions"] as const;
export const SCRAPE_STATUSES = ["running", "succeeded", "failed"] as const;
export const PROPOSAL_STATUSES = [
	"writing",
	"proposed",
	"declined",
	"queued",
	"published",
	"failed",
] as const;

export const LeadSchema = z.strictObject({
	id: z.string(),
	linkedinUrl: z.string(),
	name: z.string().nullable(),
	// Their LinkedIn profile picture; the link expires after a few weeks, so it may not load.
	pictureUrl: z.string().nullable(),
	// What they do and where they are, as the page they were added from showed it (the Chrome
	// extension sends it): "SR HR at Estarta Solutions", "Egypt".
	headline: z.string().nullable(),
	location: z.string().nullable(),
	createdAt: z.int(),
	removedAt: z.int().nullable(),
});

export type Lead = z.infer<typeof LeadSchema>;

// What adding did; mirrors `Added` in src-tauri/src/state.rs. `rejected` holds what was not a
// profile, `blocked` the profiles on the blocklist, which are never added; each as given.
const AddedSchema = z.strictObject({
	leads: z.array(LeadSchema),
	rejected: z.array(z.string()),
	blocked: z.array(z.string()),
});

export type Added = z.infer<typeof AddedSchema>;

// LinkedIn's reactions to a post, by the names LinkedIn shows; mirrors `Reaction` in
// src-tauri/src/models/proposals.rs.
export const REACTIONS = ["like", "celebrate", "support", "love", "insightful", "funny"] as const;
export type Reaction = (typeof REACTIONS)[number];

const TargetSchema = z.strictObject({
	url: z.string(),
	text: z.string().nullable(),
	author: z.string().nullable(),
	authorPicture: z.string().nullable(),
	// The author's LinkedIn page, a person's or a company's.
	authorUrl: z.string().nullable(),
});

export type Target = z.infer<typeof TargetSchema>;

// What a post shows besides its text, read from its Apify item; mirrors `Media` in
// src-tauri/src/media.rs. Its pictures in order (`photo`s, a `video`'s cover, a document's
// `page`s), and the card of what it links to: an article, a job or the document itself. Every
// picture link is LinkedIn's, signed: one that expired is left out on the native side.
const MediaSchema = z.strictObject({
	images: z.array(
		z.strictObject({
			kind: z.enum(["photo", "video", "page"]),
			url: z.string(),
			width: z.int().nullable(),
			height: z.int().nullable(),
		}),
	),
	card: z
		.strictObject({
			kind: z.enum(["article", "job", "document"]),
			title: z.string(),
			// The site ("youtube.com"), or for a job who hires and where.
			subtitle: z.string().nullable(),
			// Where it opens; null for a document, which opens on the post.
			url: z.string().nullable(),
			// An article's preview, a job's company logo.
			image: z.string().nullable(),
		})
		.nullable(),
});

export type Media = z.infer<typeof MediaSchema>;
export type MediaImage = Media["images"][number];
export type MediaCard = NonNullable<Media["card"]>;

export const ActivitySchema = z.strictObject({
	id: z.string(),
	leadId: z.string(),
	leadName: z.string().nullable(),
	leadUrl: z.string(),
	leadPicture: z.string().nullable(),
	kind: z.enum(KINDS),
	url: z.string(),
	text: z.string().nullable(),
	occurredAt: z.int().nullable(),
	target: TargetSchema.nullable(),
	// What the post shows besides its text: the lead's own post's, or for a comment or a repost,
	// the post it is on (its target).
	media: MediaSchema,
	// What a post is about, in one or two Arabic sentences, written with its proposal; null for a
	// comment, and until the proposal is written.
	summary: z.string().nullable(),
	// How a post is doing (for a repost, the original's), as a run last counted it: its reactions
	// in all, comments and reposts, and its reactions by kind, the most given first. Null for a
	// comment, and for a post collected without counts.
	engagement: z
		.strictObject({
			reactions: z.int(),
			comments: z.int(),
			shares: z.int(),
			kinds: z.array(z.strictObject({ reaction: z.enum(REACTIONS), count: z.int() })),
			countedAt: z.int(),
		})
		.nullable(),
	createdAt: z.int(),
	// When the user first saw it in the feed; null while it is new to them.
	seenAt: z.int().nullable(),
	// The proposal answering it, and where it stands; both null when it has none. The proposal
	// itself is read with `activityProposal` when its card opens it.
	proposalId: z.string().nullable(),
	proposalStatus: z.enum(PROPOSAL_STATUSES).nullable(),
});

export type Activity = z.infer<typeof ActivitySchema>;
export type Engagement = NonNullable<Activity["engagement"]>;
export type Kind = Activity["kind"];

const FeedPageSchema = z.strictObject({
	activities: z.array(ActivitySchema),
	next: z.string().nullable(),
});

export type FeedPage = z.infer<typeof FeedPageSchema>;

// Which activities the feed shows; null widens it. `from` is the previous page's `next`.
// `newAsOf`: only what was new to the user at that time (not seen, or seen since); null for all.
export type FeedQuery = {
	kind: Kind | null;
	// Only these leads' activity; every lead's when empty.
	leadIds: string[];
	from: string | null;
	newAsOf: number | null;
};

export const RunSchema = z.strictObject({
	id: z.string(),
	trigger: z.enum(["scheduled", "manual"]),
	slot: z.string().nullable(),
	status: z.enum(RUN_STATUSES),
	startedAt: z.int(),
	finishedAt: z.int().nullable(),
});

export type Run = z.infer<typeof RunSchema>;

// Where updating to the latest GitHub release stands (src-tauri/src/updates.rs): `off` in the dev
// build, `unknown` before the first check or after one failed (offline), `current` when this is
// the latest, `downloading`, `ready` or `installing` with the new version.
const UpdateSchema = z.discriminatedUnion("state", [
	z.strictObject({ state: z.literal("off") }),
	z.strictObject({ state: z.literal("unknown") }),
	z.strictObject({ state: z.literal("current") }),
	// A newer release, being downloaded in the background.
	z.strictObject({ state: z.literal("downloading"), version: z.string() }),
	// Downloaded: it installs itself when Xsocial is idle, or now from the top bar.
	z.strictObject({ state: z.literal("ready"), version: z.string() }),
	z.strictObject({ state: z.literal("installing"), version: z.string() }),
]);

export type Update = z.infer<typeof UpdateSchema>;

const StatusSchema = z.strictObject({
	running: RunSchema.nullable(),
	recent: z.array(RunSchema),
	nextRunAt: z.int().nullable(),
	// The schedule as local times of day: ["08:00", "13:00"].
	schedule: z.array(z.string()),
	// Whether the scheduled runs happen on their own; when off, only Run now collects, and
	// `nextRunAt` is null.
	autoRun: z.boolean(),
	// The saved Apify token with its middle hidden ("apify_api_4b…NoP6"); null when none is
	// saved. The token itself never reaches the window.
	apifyTokenHint: z.string().nullable(),
	launchAtLogin: z.boolean(),
	// Whether runs collect the leads' comments as well as their posts; off until turned on.
	collectComments: z.boolean(),
	// Whether the app makes things on LinkedIn through Publora (the queue, "Post now"); on until
	// turned off. Off, the user engages by hand, and approving is refused.
	scheduling: z.boolean(),
	// Whether the app gives every post its suggested reaction on its own, and reposts the ones
	// Xsocial suggests reposting, before the user approves; each paced in the queue.
	autoReact: z.boolean(),
	autoRepost: z.boolean(),
	// The most proposals of one lead that go out a day through the queue, 1 to 50; null for no
	// limit. "Post now" is not held to it.
	dailyLimit: z.int().min(1).max(50).nullable(),
	// Whether the window shows its advanced views, such as a proposal's transcript.
	advanced: z.boolean(),
	// The most posts, and comments, one run may collect across every lead: Apify stops it there.
	postsBudget: z.int(),
	commentsBudget: z.int(),
	// The saved Publora API key with its middle hidden; null when none is saved. The key itself
	// never reaches the window.
	publoraKeyHint: z.string().nullable(),
	// The LinkedIn connection comments are published as, "linkedin-Tz9W5i6ZYG"; null until one
	// is chosen.
	publoraPlatform: z.string().nullable(),
	// How many proposals Claude is writing right now.
	writing: z.int(),
	// How many approved comments wait to be published.
	queued: z.int(),
	// How many proposals failed, to be written or published, and wait to be retried or declined.
	failed: z.int(),
	// How many leads are monitored.
	leads: z.int(),
	// How many activities the user has not seen yet: the Activity tab's count.
	unseenActivities: z.int(),
	// How many proposals wait for the user's review: the Proposals tab's count.
	toReview: z.int(),
	// The app's version, "1.1.0": desktop/package.json's, which its GitHub release is tagged with.
	version: z.string(),
	// Whether a newer release is out to install, as last checked.
	update: UpdateSchema,
});

export type Status = z.infer<typeof StatusSchema>;

// The sources a run collects, each with its own budget (src-tauri/src/budget.rs).
export type Source = "posts" | "comments";

// One day of one source on the usage chart, in items as HarvestAPI bills them.
const DaySchema = z.strictObject({
	// The local date, "2026-10-11".
	date: z.string(),
	// Items Apify returned, each billed.
	used: z.int(),
	// Items the budget allows a day: the budget per run times the runs a day; 0 while off.
	budget: z.int(),
	// Items the runs would have returned without a budget; estimated when one was cut short.
	demand: z.int(),
	// What Apify charged that day, in US dollars.
	costUsd: z.number(),
});

export type Day = z.infer<typeof DaySchema>;

const SourceUsageSchema = z.strictObject({
	enabled: z.boolean(),
	// The most items one run may collect, across every lead.
	budget: z.int(),
	// Oldest first, today last.
	days: z.array(DaySchema),
});

export type SourceUsage = z.infer<typeof SourceUsageSchema>;

const UsageSchema = z.strictObject({
	posts: SourceUsageSchema,
	comments: SourceUsageSchema,
});

export type Usage = z.infer<typeof UsageSchema>;

// One day of the analytics (src-tauri/src/analytics.rs): the activities collected that local day,
// how many got a proposal, and what became of those so far. `proposed` is the sum of the
// outcomes after it.
const EngagementDaySchema = z.strictObject({
	// "2026-10-12"
	date: z.string(),
	collected: z.int(),
	proposed: z.int(),
	// Queued to be published, or published.
	approved: z.int(),
	// Settled with a reaction or a repost instead of a comment.
	engaged: z.int(),
	// Declined without a reaction or a repost.
	declined: z.int(),
	toReview: z.int(),
	writing: z.int(),
	failed: z.int(),
});

export type EngagementDay = z.infer<typeof EngagementDaySchema>;

// Oldest first, today last.
const AnalyticsSchema = z.strictObject({ days: z.array(EngagementDaySchema) });

export type Analytics = z.infer<typeof AnalyticsSchema>;

// A LinkedIn account connected to the user's Publora account (src-tauri/src/publora.rs).
const LinkedinSchema = z.strictObject({
	platformId: z.string(),
	displayName: z.string().nullable(),
	username: z.string().nullable(),
	profileImageUrl: z.string().nullable(),
	profileUrl: z.string().nullable(),
	// "active", or "reconnect_required" when it must be reconnected on app.publora.com.
	// Publora's own value, so not kebab-case, and not narrowed to these two in case it adds more.
	connectionStatus: z.string().nullable(),
});

export type Linkedin = z.infer<typeof LinkedinSchema>;

// A folder of the user's the AI engine reads, where it is (src-tauri/src/knowledge.rs).
const FolderSchema = z.strictObject({
	id: z.string(),
	path: z.string(),
	// False once it was moved or deleted; the AI engine skips it until it is back.
	found: z.boolean(),
	// How many text files and PDFs are in it, counting at most its first 10,000 entries.
	files: z.int(),
});

export type Folder = z.infer<typeof FolderSchema>;

// A file the user uploaded into the app's own knowledge folder.
const KnowledgeFileSchema = z.strictObject({
	name: z.string(),
	// In bytes.
	size: z.int(),
});

export type KnowledgeFile = z.infer<typeof KnowledgeFileSchema>;

// A page the user linked to, saved once for the AI engine (src-tauri/src/models/links.rs).
const LinkSchema = z.strictObject({
	id: z.string(),
	url: z.string(),
	// The page's own title; null when it has none.
	title: z.string().nullable(),
	// The saved page's file name in the links folder.
	file: z.string(),
	fetchedAt: z.int(),
	createdAt: z.int(),
});

export type Link = z.infer<typeof LinkSchema>;

// Everything the AI engine knows about the user.
const KnowledgeSchema = z.strictObject({
	// Followed in everything written for them; null when they wrote none.
	instructions: z.string().nullable(),
	folders: z.array(FolderSchema),
	files: z.array(KnowledgeFileSchema),
	links: z.array(LinkSchema),
});

export type Knowledge = z.infer<typeof KnowledgeSchema>;

// How to connect Claude Desktop to the app's MCP server (src-tauri/src/mcp.rs).
const ConnectionSchema = z.strictObject({
	// The claude_desktop_config.json entry for Claude Desktop's chat and Cowork. It carries no
	// token: the MCP token never reaches the window.
	claudeDesktop: z.string(),
});

export type Connection = z.infer<typeof ConnectionSchema>;

// Where Xsocial stands in Claude Desktop (src-tauri/src/claude.rs).
const ClaudeSetupSchema = z.strictObject({
	// Claude Desktop looks installed.
	installed: z.boolean(),
	// Its config has the xsocial entry.
	added: z.boolean(),
	// That entry starts this copy of the app; false after the app moved, until updated.
	current: z.boolean(),
});

export type ClaudeSetup = z.infer<typeof ClaudeSetupSchema>;

// The Chrome extension version the app bundles and the one last seen in Chrome
// (src-tauri/src/extension.rs). Only the bundled version is current.
const ExtensionVersionsSchema = z.strictObject({
	// Null when this build of the app bundles no extension.
	bundled: z.string().nullable(),
	// Null until the extension's panel connects, after the app started.
	installed: z.string().nullable(),
	current: z.boolean(),
});

export type ExtensionVersions = z.infer<typeof ExtensionVersionsSchema>;

export const ScrapeSchema = z.strictObject({
	id: z.string(),
	runId: z.string(),
	leadId: z.string(),
	source: z.enum(SOURCES),
	status: z.enum(SCRAPE_STATUSES),
	apifyRunId: z.string().nullable(),
	found: z.int().nullable(),
	added: z.int().nullable(),
	error: z.string().nullable(),
	startedAt: z.int(),
	finishedAt: z.int().nullable(),
});

export type Scrape = z.infer<typeof ScrapeSchema>;

// Whether Claude Code can write proposals (src-tauri/src/agent.rs).
const ClaudeCodeSetupSchema = z.strictObject({
	// "2.1.285 (Claude Code)"; null when it is not installed.
	version: z.string().nullable(),
	// Signed in to a Claude account; false when it is not installed.
	signedIn: z.boolean(),
});

export type ClaudeCodeSetup = z.infer<typeof ClaudeCodeSetupSchema>;

// Anthropic's Claude Code guides Settings links to: opening a terminal, and installing.
export type Guide = "terminal" | "install";

// One way to engage that Claude proposed (src-tauri/src/models/proposals.rs).
const ChoiceSchema = z.strictObject({
	id: z.string(),
	// 1 to 3, in Claude's order.
	position: z.int(),
	text: z.string(),
	// Claude's one-line reason for it.
	reason: z.string(),
	// Claude's pick, shown as "MY PICK"; exactly one choice of a proposal has it.
	pick: z.boolean(),
});

export type Choice = z.infer<typeof ChoiceSchema>;

// What Xsocial suggests doing with a post, and why: always a reaction, then "none" more, a
// "repost" or a "comment". Mirrors `Suggestion` in src-tauri/src/models/proposals.rs:
//
//   { reaction: "celebrate", action: "none", reason: "A milestone to cheer." }
//   { reaction: "like", action: "repost", reason: "Useful to your audience." }
//   { reaction: "insightful", action: "comment", reason: "Asks a question you can answer." }
export const SuggestionSchema = z.strictObject({
	reaction: z.enum(REACTIONS),
	action: z.enum(["none", "repost", "comment"]),
	reason: z.string(),
});
export type Suggestion = z.infer<typeof SuggestionSchema>;

// Who made a part on LinkedIn: the app through Publora, or the user by hand, which the app only
// recorded. Mirrors `Maker` in src-tauri/src/models/proposals/kinds.rs.
const MAKERS = ["publora", "user"] as const;

// What the user made by hand on LinkedIn, tagged by its part; mirrors `ByHand` in
// src-tauri/src/models/proposals/hand.rs:
//
//   { part: "reaction", reaction: "celebrate" }
//   { part: "repost", urn: null }
//   { part: "comment", text: "Well said!", urn: "urn:li:comment:(…)" }
export type ByHand =
	| { part: "reaction"; reaction: Reaction }
	| { part: "repost"; urn: string | null }
	| { part: "comment"; text: string; urn: string | null };

const ProposalSchema = z.strictObject({
	id: z.string(),
	activityId: z.string(),
	// A comment on the lead's post, or a reply to the lead's comment.
	kind: z.enum(["comment", "reply"]),
	status: z.enum(PROPOSAL_STATUSES),
	// Empty until Claude has written them, and for a post the user or Claude chose not to
	// comment on: approving it then sends no comment.
	choices: z.array(ChoiceSchema),
	// What Xsocial suggests doing with a post; null for a reply, and for a proposal written
	// before it suggested one.
	suggestion: SuggestionSchema.nullable(),
	// What approving it will do to the post: the suggestion's reaction and repost, as the user
	// left them. Null and false for a reply.
	plannedReaction: z.enum(REACTIONS).nullable(),
	plannedRepost: z.boolean(),
	// When the reaction and the repost are due: once approved, or before that when the user lets
	// the app make them on its own (Settings); cleared once made.
	reactionDueAt: z.int().nullable(),
	repostDueAt: z.int().nullable(),
	// The comment: the approved choice as the user left it and when it is due, set once
	// approved, or what the user wrote by hand; when it was published, and who made it. A
	// comment made by hand has no URN when the user marked it done themselves.
	text: z.string().nullable(),
	scheduledAt: z.int().nullable(),
	publishedAt: z.int().nullable(),
	linkedinUrn: z.string().nullable(),
	commentedBy: z.enum(MAKERS).nullable(),
	// The reaction given to the post, when and by whom, and when it was reposted, by whom.
	reaction: z.enum(REACTIONS).nullable(),
	reactedAt: z.int().nullable(),
	reactedBy: z.enum(MAKERS).nullable(),
	repostedAt: z.int().nullable(),
	repostedBy: z.enum(MAKERS).nullable(),
	error: z.string().nullable(),
	createdAt: z.int(),
	updatedAt: z.int(),
});

export type Proposal = z.infer<typeof ProposalSchema>;
export type ProposalStatus = Proposal["status"];

const ProposalCardSchema = z.strictObject({
	proposal: ProposalSchema,
	// The activity it answers; null only if it was deleted, which the app never does.
	activity: ActivitySchema.nullable(),
});

export type ProposalCard = z.infer<typeof ProposalCardSchema>;

// One thing the user taught Claude about engaging with a lead (src-tauri/src/models/notes.rs).
const NoteSchema = z.strictObject({
	id: z.string(),
	leadId: z.string(),
	text: z.string(),
	createdAt: z.int(),
});

export type Note = z.infer<typeof NoteSchema>;

// A conversation with the Xsocial agent (src-tauri/src/models/chats.rs).
const ChatSchema = z.strictObject({
	id: z.string(),
	// The start of its first message; null until the user writes in it.
	title: z.string().nullable(),
	createdAt: z.int(),
	updatedAt: z.int(),
});

export type Chat = z.infer<typeof ChatSchema>;

const MessageSchema = z.strictObject({
	id: z.string(),
	chatId: z.string(),
	// `claude`: the agent's answer; `error`: why it could not answer the message before it;
	// `tool`: a tool it called while answering, whose name is the text.
	role: z.enum(["user", "claude", "error", "tool"]),
	text: z.string(),
	// What the agent gave the tool, any JSON; only for a tool. Shown as it is, never interpreted.
	toolInput: z.json().nullable(),
	// Only for a tool.
	toolStatus: z.enum(["running", "done", "failed"]).nullable(),
	// What the tool returned, as text (its JSON, or why it failed); only for a tool once it
	// returned, and null for one recorded before the app kept it.
	toolOutput: z.string().nullable(),
	// The proposal it carries, shown as its card.
	proposalId: z.string().nullable(),
	createdAt: z.int(),
});

export type Message = z.infer<typeof MessageSchema>;

// One thing the AI engine did while writing a proposal (src-tauri/src/transcript.rs), tagged by
// `kind`: what it wrote, what it thought, or a tool it called with what it gave the tool (any
// JSON) and what the tool returned (its text, which may be JSON; null when the attempt ended
// before the tool answered).
const StepSchema = z.discriminatedUnion("kind", [
	z.strictObject({ kind: z.literal("text"), text: z.string() }),
	z.strictObject({ kind: z.literal("thinking"), text: z.string() }),
	z.strictObject({
		kind: z.literal("tool"),
		name: z.string(),
		input: z.json(),
		output: z.string().nullable(),
		failed: z.boolean(),
	}),
]);

export type Step = z.infer<typeof StepSchema>;

// One time the AI engine was asked: how it ended (`accepted`; `refused` for breaking a rule, or
// `failed` for not answering, each with why), the model, its steps, its end (the answer, an
// error, cost, duration and turns; null when cut short), and every raw message (any JSON).
const AttemptSchema = z.strictObject({
	outcome: z.enum(["accepted", "refused", "failed"]),
	reason: z.string().nullable(),
	model: z.string().nullable(),
	steps: z.array(StepSchema),
	end: z
		.strictObject({
			answer: z.json().nullable(),
			error: z.string().nullable(),
			costUsd: z.number().nullable(),
			durationMs: z.int().nullable(),
			turns: z.int().nullable(),
		})
		.nullable(),
	messages: z.array(z.json()),
});

export type Attempt = z.infer<typeof AttemptSchema>;

// What the AI engine was given and did while writing a proposal: the system prompt and the
// question (Markdown), the schema its answer had to match (any JSON), the tools and folders it
// could read, and each attempt.
const TranscriptSchema = z.strictObject({
	system: z.string(),
	prompt: z.string(),
	// The links of the post's images attached to the prompt, in order; empty for a transcript
	// kept before images were attached.
	images: z.array(z.string()),
	schema: z.json(),
	tools: z.array(z.string()),
	folders: z.array(z.string()),
	attempts: z.array(AttemptSchema),
});

export type Transcript = z.infer<typeof TranscriptSchema>;

const ChatViewSchema = z.strictObject({
	chat: ChatSchema,
	messages: z.array(MessageSchema),
	// Claude is answering the last message now.
	answering: z.boolean(),
});

export type ChatView = z.infer<typeof ChatViewSchema>;

// Calls a command and parses its answer. A command that fails rejects with its message. An
// answer that does not fit its schema means the window and the native side are out of step (an
// update reached one before the other): that rejects with a sentence the user can act on, and the
// details go to the console for whoever debugs it.
async function call<T>(schema: z.ZodType<T>, command: string, args?: Record<string, unknown>) {
	const parsed = schema.safeParse(await invoke(command, args));
	if (parsed.success) return parsed.data;
	console.error(`"${command}" answered in an unexpected shape`, parsed.error.issues);
	throw new Error("This window is out of date with the app. Restart Xsocial to finish updating.");
}

export const api = {
	leads: () => call(z.array(LeadSchema), "leads"),
	addLeads: (text: string) => call(AddedSchema, "add_leads", { text }),
	removeLead: (id: string) => call(z.boolean(), "remove_lead", { id }),
	// How many of the leads were removed.
	removeLeads: (ids: string[]) => call(z.int(), "remove_leads", { ids }),
	feed: (query: FeedQuery) => call(FeedPageSchema, "feed", { query }),
	markSeen: (ids: string[]) => call(z.int(), "mark_seen", { ids }),
	claudeCode: () => call(ClaudeCodeSetupSchema, "claude_code"),
	openGuide: (guide: Guide) => call(z.null(), "open_guide", { guide }),
	status: () => call(StatusSchema, "status"),
	scrapes: (runId: string) => call(z.array(ScrapeSchema), "scrapes", { runId }),
	runNow: () => call(z.null(), "run_now"),
	checkForUpdate: () => call(UpdateSchema, "check_for_update"),
	// Never resolves when it succeeds: the app restarts into the new version.
	installUpdate: () => call(z.null(), "install_update"),
	setApifyToken: (token: string) => call(z.null(), "set_apify_token", { token }),
	setLaunchAtLogin: (enabled: boolean) => call(z.null(), "set_launch_at_login", { enabled }),
	// What runs spent on Apify over the last `days` days, today included.
	usage: (days: number) => call(UsageSchema, "usage", { days }),
	analytics: (days: number) => call(AnalyticsSchema, "analytics", { days }),
	setCollectComments: (enabled: boolean) => call(z.null(), "set_collect_comments", { enabled }),
	// Turning one off also drops what it planned and has not done yet.
	setAutoReact: (enabled: boolean) => call(z.null(), "set_auto_react", { enabled }),
	setAutoRepost: (enabled: boolean) => call(z.null(), "set_auto_repost", { enabled }),
	// Turning it off pauses the queue and drops the reactions and reposts planned on their own.
	setScheduling: (enabled: boolean) => call(z.null(), "set_scheduling", { enabled }),
	setAdvanced: (enabled: boolean) => call(z.null(), "set_advanced", { enabled }),
	// Turned back on, the runs start with the next scheduled time; one missed while off is skipped.
	setAutoRun: (enabled: boolean) => call(z.null(), "set_auto_run", { enabled }),
	// What the AI engine was given and did while writing a proposal (src-tauri/src/transcript.rs);
	// null when there is none (still being written, or written before transcripts were kept).
	proposalTranscript: (id: string) =>
		call(TranscriptSchema.nullable(), "proposal_transcript", { id }),
	// Between 1 and 10,000 items; a toast says why otherwise.
	setBudget: (budget: { source: Source; items: number }) => call(z.null(), "set_budget", budget),
	// Between 1 and 50, or null for no limit; a toast says why otherwise.
	setDailyLimit: (limit: number | null) => call(z.null(), "set_daily_limit", { limit }),
	setPubloraKey: (key: string) => call(z.null(), "set_publora_key", { key }),
	// Asks Publora, so it fails (with a toast) while the key is missing or wrong.
	publoraConnections: () => call(z.array(LinkedinSchema), "publora_connections"),
	setPubloraPlatform: (platformId: string) =>
		call(z.null(), "set_publora_platform", { platformId }),
	knowledge: () => call(KnowledgeSchema, "knowledge"),
	setInstructions: (text: string) => call(z.null(), "set_instructions", { text }),
	// Opens the system's folder picker; null when the user cancelled.
	chooseFolder: () => call(FolderSchema.nullable(), "choose_knowledge_folder"),
	removeFolder: (id: string) => call(z.boolean(), "remove_knowledge_folder", { id }),
	// Opens the system's file picker and copies the files chosen; none when the user cancelled.
	chooseFiles: () => call(z.array(KnowledgeFileSchema), "choose_knowledge_files"),
	removeFile: (name: string) => call(z.boolean(), "remove_knowledge_file", { name }),
	// Fetches the page before it answers, so it can take a few seconds; a page behind a sign-in
	// fails, with a toast that says so.
	addLink: (url: string) => call(LinkSchema, "add_link", { url }),
	refreshLink: (id: string) => call(LinkSchema, "refresh_link", { id }),
	removeLink: (id: string) => call(z.boolean(), "remove_link", { id }),
	mcpConnection: () => call(ConnectionSchema, "mcp_connection"),
	claudeDesktop: () => call(ClaudeSetupSchema, "claude_desktop"),
	addToClaudeDesktop: () => call(ClaudeSetupSchema, "add_to_claude_desktop"),
	removeFromClaudeDesktop: () => call(ClaudeSetupSchema, "remove_from_claude_desktop"),
	extensionVersions: () => call(ExtensionVersionsSchema, "extension_versions"),
	// Saves the extension to ~/Downloads/Xsocial Extension, shows it in Finder, returns the path.
	downloadExtension: () => call(z.string(), "download_extension"),
	openLinkedin: (url: string) => call(z.null(), "open_linkedin", { url }),
	// Any web page (http or https), for links in the agent's answers.
	openLink: (url: string) => call(z.null(), "open_link", { url }),
	proposals: (status: ProposalStatus) => call(z.array(ProposalCardSchema), "proposals", { status }),
	activityProposal: (activityId: string) =>
		call(ProposalSchema.nullable(), "activity_proposal", { activityId }),
	proposal: (id: string) => call(ProposalCardSchema.nullable(), "proposal", { id }),
	// Queued a random 10 to 20 minutes after the comments already queued, from 9am to 9pm. With
	// `now`, published on LinkedIn before it answers, skipping the queue and the hours; it fails
	// (with a toast) until Publora is set up, or with Publora's reason.
	// Everything the proposal will do, queued part by part; or sent at once with `now`. `text`
	// is the comment, null for a post without one.
	approveProposal: (approval: { id: string; text: string | null; now: boolean }) =>
		call(ProposalSchema, "approve_proposal", approval),
	// A queued proposal, back to review before it goes out; or sent at once instead.
	cancelProposal: (id: string) => call(ProposalSchema, "cancel_proposal", { id }),
	publishProposalNow: (id: string) => call(ProposalSchema, "publish_proposal_now", { id }),
	// The lead's post's reaction and repost. In review, they change what approving it does; on
	// a settled post, they act on LinkedIn at once.
	reactProposal: (reaction: { id: string; reaction: Reaction }) =>
		call(ProposalSchema, "react_proposal", reaction),
	unreactProposal: (id: string) => call(ProposalSchema, "unreact_proposal", { id }),
	repostProposal: (id: string) => call(ProposalSchema, "repost_proposal", { id }),
	unrepostProposal: (id: string) => call(ProposalSchema, "unrepost_proposal", { id }),
	// A post in review, without its comment: approving it sends only its reaction and repost.
	removeComment: (id: string) => call(ProposalSchema, "remove_comment", { id }),
	declineProposal: (id: string) => call(z.boolean(), "decline_proposal", { id }),
	// What the user made by hand on LinkedIn: it becomes what the proposal does, leaves the queue,
	// and publishes the proposal once nothing is left. Works with scheduling on or off.
	recordByHand: (record: { id: string; made: ByHand }) =>
		call(ProposalSchema, "record_by_hand", record),
	retryProposal: (id: string) => call(z.boolean(), "retry_proposal", { id }),
	leadNotes: (leadId: string) => call(z.array(NoteSchema), "lead_notes", { leadId }),
	addNote: (note: { leadId: string; text: string }) => call(NoteSchema, "add_note", note),
	updateNote: (note: { id: string; text: string }) => call(NoteSchema, "update_note", note),
	removeNote: (id: string) => call(z.boolean(), "remove_note", { id }),
	chats: () => call(z.array(ChatSchema), "chats"),
	startChat: () => call(ChatSchema, "start_chat"),
	chat: (id: string) => call(ChatViewSchema.nullable(), "chat", { id }),
	// The agent's answer arrives later, with the `monitor-changed` event.
	// With `proposalId`, the message carries that proposal and the agent is given all of it.
	sendMessage: (message: { chatId: string; text: string; proposalId: string | null }) =>
		call(MessageSchema, "send_message", message),
	deleteChat: (id: string) => call(z.boolean(), "delete_chat", { id }),
};

// Runs a command for a button and shows any failure as a toast, e.g. "add your Apify API token in
// Settings first". True when it worked, so the caller can move on (close a form, clear a field).
export async function attempt(action: () => Promise<unknown>): Promise<boolean> {
	const result = await safeAsync(action);
	const error = result.error();
	if (error) toast(error.message);
	return error === undefined;
}
