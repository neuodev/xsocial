import {
	type ActivityCard,
	ActivityCardSchema,
	type CardPage,
	CardPageSchema,
	type Chat,
	type ChatChanges,
	ChatChangesSchema,
	ChatSchema,
	type ChatSince,
	type ChatView,
	ChatViewSchema,
	type Company,
	type CompanyId,
	type CompanyLeads,
	CompanyLeadsSchema,
	CompanyPageSchema,
	CompanySchema,
	type ConnectionState,
	type Engage,
	type Followed,
	FollowedSchema,
	type Importance,
	type Lead,
	type LeadId,
	LeadIdSchema,
	LeadSchema,
	type LeadStage,
	LeadStageSchema,
	type LinkedinPlan,
	type Mark,
	type MemberVisits,
	MemberVisitsSchema,
	type Message,
	type MessageImage,
	MessageImageSchema,
	MessageSchema,
	type ProposalCard,
	ProposalCardSchema,
	type ReferableKind,
	type ReferencePage,
	ReferencePageSchema,
	type Seen,
	type ToReview,
	ToReviewSchema,
	unseen,
} from "@xsocial/common";
import type { AttachmentRef, FileToSend } from "@xsocial/ui";
import { z } from "zod";

import { channelFor } from "@/channel";
import type { Engaged } from "@/engaged";
import type { Notified } from "@/notifications";
import type { Page } from "@/page";
import type { ShownReply } from "@/seen";
import type { Viewer } from "@/viewers";
import type { QueuedVisit } from "@/visits";

// The Xsocial desktop app, reached through Chrome's native messaging: Chrome starts the app's
// executable as a "host" (src-tauri/src/chrome.rs), which relays to the running app's MCP server
// (src-tauri/src/mcp.rs), starting the app if needed. So the panel calls the same tools Claude
// does, and the chats with the Xsocial agent, which the app serves to this extension alone (it
// names itself `xsocial-extension` in the handshake), as JSON-RPC:
//
//   panel → app:  { jsonrpc: "2.0", id: 2, method: "tools/call",
//                   params: { name: "find_lead", arguments: { profile: "https://…/in/jane" } } }
//   app → panel:  { jsonrpc: "2.0", id: 2, result: { structuredContent: { lead: {…} }, … } }
//
// One connection lives as long as the panel. MCP needs a handshake first (`initialize`, then
// `notifications/initialized`), which `connect` does once; every call waits for it.

// The host of this copy's channel (channel.ts): the dev extension reaches the dev app, the prod
// extension the installed one.
const HOST = channelFor(import.meta.env.MODE).host;

// A lead, a profile to add and a company's leads are the very JSON the window reads, so their
// schemas are shared (@xsocial/common); re-exported for the extension's modules.
export { type CompanyLeads, type Lead, LeadSchema, type Seen, unseen };

// The extension version the app bundles and the one this extension reported; mirrors
// `Versions` in src-tauri/src/extension.rs. Only the bundled version works with the app:
//   { bundled: "0.2.0", installed: "0.2.0", current: true }
//   { bundled: "0.3.0", installed: "0.2.0", current: false }  (download the app's copy)
export const VersionsSchema = z.strictObject({
	// Null when the app was built without an extension in it.
	bundled: z.string().nullable(),
	installed: z.string().nullable(),
	current: z.boolean(),
});
export type Versions = z.infer<typeof VersionsSchema>;

// Which leads list_leads answers with (src-tauri/src/search.rs, `Query`). Every part is optional,
// and those given must all hold:
//
// | part       | keeps a lead whose…                                                     | e.g.                   |
// | ---------- | ----------------------------------------------------------------------- | ---------------------- |
// | `profiles` | profile is one of these, in any form                                    | the people a page shows |
// | `search`   | name, headline, location or profile holds every word, whatever the case | "recruiter cairo"      |
// | `regex`    | name, headline, location or profile matches; case-sensitive unless (?i) | "(?i)^ahmed"           |
//
// `limit` is how many a page holds, 1 to 100, 50 when left out; `cursor` is where the page
// starts, the `next` of the page before, the first page when left out. `{}` is the first 50 leads.
export type LeadsQuery = {
	profiles?: string[];
	search?: string;
	regex?: string;
	cursor?: string;
	limit?: number;
};

// A page of list_leads' answer (src-tauri/src/search.rs, `Page`), oldest first: at most 100
// leads, how many match in all, and the lead the next page starts at, to pass back as `cursor`,
// null after the last. For leads 1 to 120 matching and the default limit:
//
// | asked with   | leads   | total | next  |
// | ------------ | ------- | ----- | ----- |
// | no cursor    | 1–50    | 120   | 51's  |
// | 51's         | 51–100  | 120   | 101's |
// | 101's        | 101–120 | 120   | null  |
const PageSchema = z.strictObject({
	leads: z.array(LeadSchema),
	total: z.int().min(0),
	next: z.string().nullable(),
});
export type LeadsPage = z.infer<typeof PageSchema>;

// find_lead's answer: the lead, or null when the profile is not on the list.
const FoundSchema = z.strictObject({ lead: LeadSchema.nullable() });

// add_leads' answer (src-tauri/src/state.rs, `Added`): the leads added or already on the list,
// `rejected` what was given that is not a profile, and `blocked` the profiles on the blocklist,
// which are never added; each of the last two as it was given.
const AddedSchema = z.strictObject({
	leads: z.array(LeadSchema),
	rejected: z.array(z.string()),
	blocked: z.array(z.string()),
});
export type Added = z.infer<typeof AddedSchema>;

// A profile on the blocklist, which the app never adds as a lead; mirrors `Blocked` in
// src-tauri/src/models/blocklist.rs.
export const BlockedSchema = z.strictObject({
	id: z.string(),
	// Canonical: "https://www.linkedin.com/in/jane-doe".
	linkedinUrl: z.string(),
	createdAt: z.int(),
});
export type Blocked = z.infer<typeof BlockedSchema>;

// The blocklist tools' results, mirroring `BlocklistView`, `BlockedAdded` and `Removed` in
// src-tauri/src/mcp.rs and state.rs.
const BlocklistSchema = z.strictObject({ blocked: z.array(BlockedSchema) });
const BlockedAddedSchema = z.strictObject({
	blocked: z.array(BlockedSchema),
	rejected: z.array(z.string()),
	removedLeads: z.int(),
});
export type BlockedAdded = z.infer<typeof BlockedAddedSchema>;
const RemovedSchema = z.strictObject({ removed: z.boolean() });

// archive_leads' and unarchive_leads' answers (src-tauri/src/mcp.rs, `ArchivedCount`,
// `UnarchivedCount`): how many leads changed.
const ArchivedCountSchema = z.strictObject({ archived: z.int() });
const UnarchivedCountSchema = z.strictObject({ unarchived: z.int() });

// A lead's view of the user's profile; mirrors `ProfileView` in src-tauri/src/models/viewings.rs.
// About when, as precise as LinkedIn said it: `precision` is the unit it rounded to.
//   { id: "…", leadId: "…", viewedAt: 1790914000000, precision: 86400000,
//     headline: "EBU Solutions Architect & Business Analyst @ e&", createdAt: 1791000000500 }
export const ProfileViewSchema = z.strictObject({
	id: z.string(),
	leadId: LeadIdSchema,
	viewedAt: z.int(),
	precision: z.int(),
	headline: z.string().nullable(),
	createdAt: z.int(),
});
export type ProfileView = z.infer<typeof ProfileViewSchema>;

// A lead who viewed the user's profile, with their views, the latest first; mirrors `LeadViews`
// in src-tauri/src/state.rs, inside `Viewers` in mcp.rs.
const LeadViewsSchema = z.strictObject({ lead: LeadSchema, views: z.array(ProfileViewSchema) });
export type LeadViews = z.infer<typeof LeadViewsSchema>;
const ViewersSchema = z.strictObject({ leads: z.array(LeadViewsSchema) });

// The refs tools' result, mirroring `Refs` in src-tauri/src/mcp.rs. A ref is the very JSON the
// window reads, so its schema is shared (@xsocial/common).

// The review tools' results, mirroring `Review` (activities_for_comments) and `Recorded` in
// src-tauri/src/mcp.rs; review itself answers a page (CardPageSchema). An
// activity card (the activity, its proposal, schedules, engagements and responses) is the very
// JSON the window reads, so its schema is shared (@xsocial/common).
const ReviewSchema = z.strictObject({ activities: z.array(ActivityCardSchema) });
const RecordedSchema = z.strictObject({ activities: z.array(ActivityCardSchema) });

// How many activities a page of To review holds: each card is tall, so a few screens of the
// panel, as the desktop window's page.
const REVIEW_PAGE = 20;

// How many companies, or a company's leads, the panel reads at once: a narrow panel's few
// screens.
const COMPANIES_PAGE = 50;

// The chat tools' results, mirroring `Chats`, `Opened` and `Deleted` in src-tauri/src/mcp.rs. A
// chat, its messages and a proposal card are the very JSON the window reads (@xsocial/common).
const ChatsSchema = z.strictObject({ chats: z.array(ChatSchema) });
const OpenedSchema = z.strictObject({ chat: ChatViewSchema.nullable() });
const ChangesOfChatSchema = z.strictObject({ changes: ChatChangesSchema.nullable() });
const DeletedSchema = z.strictObject({ deleted: z.boolean() });

/**
 * find_company's answer (src-tauri/src/mcp/companies.rs, `FoundCompany`): the company the org
 * follows at a page, or null.
 */
const FoundCompanySchema = z.strictObject({ company: CompanySchema.nullable() });

/** list_lead_companies' answer: the companies a lead works at. */
const CompanyListSchema = z.strictObject({ companies: z.array(CompanySchema) });

/** link_leads_to_company's answer: how many were linked anew. */
const LinkedSchema = z.strictObject({ linked: z.int() });
/** unlink_leads_from_company's answer: how many were linked. */
const UnlinkedSchema = z.strictObject({ unlinked: z.int() });
// What a tool that only acts answers: what it did, "Opened.".
const DoneSchema = z.strictObject({ message: z.string() });

/** How many of the visits sent were new, as record_visits answers it. */
const RecordedVisitsSchema = z.strictObject({ recorded: z.int() });

/**
 * How the user stood to a profile's person when its page showed it (connection.ts), for
 * record_connections; mirrors `ConnectionReading` in src-tauri/src/remote/stages.rs.
 *
 *   { leadUrl: "https://www.linkedin.com/in/jane-doe", state: "invited", source: "page",
 *     seenAt: 1795000000000 }
 */
export type ConnectionReading = {
	/** The profile, in the form the app stores a lead's in (linkedin.ts, `leadUrl`). */
	leadUrl: string;
	state: ConnectionState;
	/** Always the page: the extension only says what a profile showed. */
	source: "page";
	/** When the page showed it, in milliseconds. */
	seenAt: number;
};

/** record_connections' answer: how many of the readings were of leads. */
const RecordedReadingsSchema = z.strictObject({ recorded: z.int() });

// JSON-RPC and MCP envelopes, reduced to the fields used here. `z.object`, not strict: the
// protocol allows fields this client does not use (`_meta`, annotations), and a strict schema
// would reject every answer that has them. The tools' own results above are strict.
const ResponseSchema = z.object({
	id: z.number(),
	result: z.unknown().optional(),
	error: z.object({ message: z.string() }).optional(),
});

const CallResultSchema = z.object({
	structuredContent: z.unknown().optional(),
	isError: z.boolean().optional(),
	content: z.array(z.object({ type: z.string(), text: z.string().optional() })).optional(),
});

// A request waiting for its answer, by JSON-RPC id.
type Waiting = { resolve: (result: unknown) => void; reject: (error: Error) => void };

/**
 * Explains why the app cannot be reached, as Chrome reports it, in words the user can act on:
 *
 *   "Specified native messaging host not found." → the app has never run (it registers itself)
 *   "Native host has exited."                    → the app quit, restarted or updated
 *   anything else                                → passed on as it is
 */
function explainUnreachable(chromeMessage: string): string {
	if (chromeMessage.includes("not found")) {
		return "Open the Xsocial app once so Chrome can find it.";
	}
	if (chromeMessage.includes("Native host has exited")) {
		return "The app quit or restarted. Open it, then try again.";
	}
	return chromeMessage;
}

export type Desktop = {
	// Whether the connection is gone (the app quit, or never answered); a closed one is
	// replaced by a new `connect()`.
	closed: () => boolean;
	// Ends the connection, so Chrome stops the host it started; for callers that only need it
	// for a moment (the service worker's visit.ts), unlike the panel, which keeps its own.
	close: () => void;
	// Reports this extension's version (its manifest's) and hears whether the app works with it.
	checkVersion: () => Promise<Versions>;
	// A page of the leads on the list matching `query`, oldest first: only some `profiles` (in any
	// form), words to `search`, a `regex`; `cursor` the `next` of the page before, `limit` 1 to
	// 100. Every part optional: `{}` is the first 50 leads.
	listLeads: (query: LeadsQuery) => Promise<LeadsPage>;
	// The lead of a profile, on the list or archived (its `archivedAt` set); null for neither.
	findLead: (profile: string) => Promise<Lead | null>;
	addLead: (person: Seen) => Promise<Lead>;
	// Archives a lead, by id: out of runs and the review until unarchived; whether it was on the
	// list.
	archiveLead: (leadId: string) => Promise<boolean>;
	// Puts an archived lead, by id, back on the list; whether it was archived.
	unarchiveLead: (leadId: string) => Promise<boolean>;
	/**
	 * Stops monitoring a lead, by id, its history kept for when they are added again; whether
	 * there was one.
	 */
	removeLead: (leadId: LeadId) => Promise<boolean>;
	/** The company the org follows at a company page (any of its pages); null for none. */
	findCompany: (page: string) => Promise<Company | null>;
	/**
	 * Follows the company of a page, looked up on LinkedIn behind it; one followed already comes
	 * back as it is (`added` false).
	 */
	followCompany: (page: string) => Promise<Followed>;
	/**
	 * The companies followed holding every word of `search` ("" for all), the latest first, a
	 * page of them, for linking a lead to one.
	 */
	companies: (search: string) => Promise<Company[]>;
	/** A page of a company's leads, from the lead `cursor` on (null for the first). */
	companyLeads: (companyId: CompanyId, cursor: LeadId | null) => Promise<CompanyLeads>;
	/** Links leads to a company; how many were linked anew. */
	linkLeads: (companyId: CompanyId, leads: LeadId[]) => Promise<number>;
	/** Unlinks leads from a company; how many were linked. */
	unlinkLeads: (companyId: CompanyId, leads: LeadId[]) => Promise<number>;
	/** The companies a lead works at. */
	leadCompanies: (leadId: LeadId) => Promise<Company[]>;
	// Adds several profiles in one call, with what their pages show; one already on the list
	// comes back as it is, with anything it was missing filled in. Fails when every one of them
	// is on the blocklist, saying so; otherwise the blocked ones are in `blocked`.
	addLeads: (people: Seen[]) => Promise<Added>;
	// The profiles never added as leads, the latest blocked first.
	listBlocklist: () => Promise<Blocked[]>;
	// Blocks profiles, in any form; one that is a lead is taken off the leads.
	block: (profiles: string[]) => Promise<BlockedAdded>;
	// Takes a profile off the blocklist; false when it was not on it.
	unblock: (profile: string) => Promise<boolean>;
	// A page of the leads' activities waiting for the user's review, the most important first,
	// then newest, each with its proposal, schedules and engagements: of one level of `importance`
	// (null for all, the unranked ones with medium), from the activity `cursor` on (the previous
	// page's `next`, null for the first).
	review: (importance: Importance | null, cursor: string | null) => Promise<CardPage>;
	// How many activities wait for review, in all and at each level: To review's tabs' counts.
	countToReview: () => Promise<ToReview>;
	// A page of the activities snoozed out of the review until later (To review's Snoozed tab),
	// from the activity `cursor` on (the previous page's `next`, null for the first).
	snoozed: (cursor: string | null) => Promise<CardPage>;
	// Snoozes an activity out of the review until tomorrow, when it is back on its own.
	snoozeActivity: (activityId: string) => Promise<ActivityCard>;
	// Wakes a snoozed activity: back in the review now.
	wakeActivity: (activityId: string) => Promise<ActivityCard>;
	// Settles an activity, taking it off the review: the user engaged with it, or chose not to.
	settleActivity: (activityId: string) => Promise<ActivityCard>;
	// Schedules the engagement the user composed for an activity in the paced queue, or, `now`,
	// sends it at once; refused, saying why, while scheduling is off (the window's Settings), or
	// for nothing to send. The activity as it then stands, with its new schedules.
	scheduleEngagement: (request: {
		activityId: string;
		engage: Engage;
		now: boolean;
	}) => Promise<ActivityCard>;
	// A page of the activities archived out of the review (To review's Archived tab), from the
	// activity `cursor` on (the previous page's `next`, null for the first).
	archived: (cursor: string | null) => Promise<CardPage>;
	// Archives an activity out of the review, until unarchived or deleted.
	archiveActivity: (activityId: string) => Promise<ActivityCard>;
	// Unarchives an activity: back in the review now.
	unarchiveActivity: (activityId: string) => Promise<ActivityCard>;
	// Deletes an activity for good: out of every list, never collected again.
	deleteActivity: (activityId: string) => Promise<ActivityCard>;
	// Records what the user made by hand on the post or comment LinkedIn calls `linkedinId`
	// (engaged.ts), as an engagement; the activities it changed, none for one no lead wrote.
	recordEngaged: (engaged: Engaged) => Promise<ActivityCard[]>;
	// Records a response to the user's comment a notification tells (notifications.ts), on the
	// comment it answers; the activities it changed, none for one recorded already or a comment
	// on no lead's activity.
	recordResponse: (notified: Notified) => Promise<ActivityCard[]>;
	// Completes the replies to the user's comments recorded from notifications with the whole
	// text a post's page shows (seen.ts, `othersCommentsIn`); the activities it changed, none
	// when the page shows no recorded reply.
	completeReplies: (replies: ShownReply[]) => Promise<ActivityCard[]>;
	// Records the views of the user's profile by the leads among the viewers LinkedIn's "Who's
	// viewed your profile" page lists (viewers.ts); the leads whose views changed.
	recordProfileViews: (viewers: Viewer[]) => Promise<LeadViews[]>;
	// The leads among these profiles, in their order, each once, with their views.
	profileViewers: (profiles: string[]) => Promise<LeadViews[]>;
	// The leads' activities the user's comments are on, by the comments' URNs, in their order,
	// each once, with their engagements and responses; none for comments the app does not have.
	activitiesForComments: (commentUrns: string[]) => Promise<ActivityCard[]>;
	// One proposal with the activity it answers, for its card in a chat with the agent.
	proposal: (proposalId: string) => Promise<ProposalCard>;
	// The chats with the Xsocial agent, the same as the desktop window's, the latest written in
	// first.
	chats: () => Promise<Chat[]>;
	startChat: () => Promise<Chat>;
	// A chat with its messages, and whether the agent is answering in it; null for an unknown id.
	chat: (chatId: string) => Promise<ChatView | null>;
	// What changed in a chat since the panel last read it (`since`: its last message, its tool
	// calls still running); null for an unknown id.
	chatChanges: (chatId: string, since: ChatSince) => Promise<ChatChanges | null>;
	// Writes in a chat; the agent answers in the background, its answer arriving in `chat`. With
	// `page`, the page open beside the panel (page.ts), which the agent can read; with `images`
	// (shrunk by the composer), the agent sees them; with `files` (any but images, as its text
	// names them, `file:0`), the agent reads them; with `attachments`, the ideas and posts its
	// text references, which the app reads and keeps with it. Chrome sends the app up to 64 MB a
	// message, room for 10 files of 10 MB in base64 (about 13.3 MB each).
	sendMessage: (message: {
		chatId: string;
		text: string;
		proposalId: string | null;
		attachments: AttachmentRef[];
		page: Page | null;
		images: MessageImage[];
		files: FileToSend[];
	}) => Promise<Message>;
	// An image sent with a message, by the id its message lists, for the chat to show: under the
	// 1 MB Chrome takes from the app in one message, as the app keeps each under 700 KB.
	messageImage: (imageId: string) => Promise<MessageImage>;
	deleteChat: (chatId: string) => Promise<boolean>;
	// Opens a file sent with a message of the chat in the system's own app for it, on this
	// computer.
	openMessageFile: (file: { chatId: string; fileId: string }) => Promise<void>;
	// What "@" offers in the message box for what was typed after it: what holds its words, of
	// `kind` only, a page from `from`, or of every kind for null, as one page.
	searchReferences: (search: {
		query: string;
		kind: ReferableKind | null;
		from: string | null;
	}) => Promise<ReferencePage>;
	/** Records the LinkedIn pages the user's account viewed (visits.ts); how many were new. */
	recordVisits: (visits: QueuedVisit[]) => Promise<number>;
	// Records how the user stands to the people of profiles opened (connected.ts), as their pages
	// showed it; how many were of leads, the others counting for nothing.
	recordConnections: (readings: ConnectionReading[]) => Promise<number>;
	// A lead's stage: why, since when, each member's connection, the marks and its history.
	leadStage: (leadId: LeadId) => Promise<LeadStage>;
	// Marks a lead with what only the user can say: they sent the first message, or became a customer.
	setLeadMark: (leadId: LeadId, mark: Mark) => Promise<void>;
	// Takes a mark of the user's back from a lead.
	clearLeadMark: (leadId: LeadId, mark: Mark) => Promise<void>;
	// The user's own warm leads, to connect with now, a page from the lead `cursor` on (null for
	// the first), with how many there are in all.
	leadsToConnect: (cursor: string | null) => Promise<LeadsPage>;
	/** The profiles the user's account viewed, against the limits of their LinkedIn plan. */
	countVisits: () => Promise<MemberVisits>;
	/** Sets the user's LinkedIn plan; null forgets it, which weighs them as `free`. */
	setLinkedinPlan: (plan: LinkedinPlan | null) => Promise<void>;
};

// Opens the connection and returns the app's actions. A failure to connect, or the app going
// away later, rejects every pending and future call with the reason.
export function connect(): Desktop {
	const port = chrome.runtime.connectNative(HOST);
	/** The requests waiting for the app's answer, by their id. */
	const waitingById = new Map<number, Waiting>();
	/** The id the next request takes: 1, then 2, 3… */
	let nextId = 1;
	/** Why the connection is gone, once it is; null while it is open. */
	let closedError: Error | null = null;

	/** Settles the request an answer is for; an answer to no waiting request is passed over. */
	port.onMessage.addListener((raw: unknown) => {
		const answer = ResponseSchema.safeParse(raw);
		if (!answer.success) return;
		const waitingRequest = waitingById.get(answer.data.id);
		if (!waitingRequest) return;
		waitingById.delete(answer.data.id);
		if (answer.data.error) waitingRequest.reject(new Error(answer.data.error.message));
		else waitingRequest.resolve(answer.data.result);
	});

	/** Fails every waiting request with why the connection went. */
	port.onDisconnect.addListener(() => {
		const reason = chrome.runtime.lastError?.message;
		closedError = new Error(explainUnreachable(reason ?? "The Xsocial app closed the connection."));
		for (const waitingRequest of waitingById.values()) waitingRequest.reject(closedError);
		waitingById.clear();
	});

	/** Sends a JSON-RPC request, and waits for its answer. */
	function sendRequest(method: string, params: object): Promise<unknown> {
		if (closedError) return Promise.reject(closedError);
		const id = nextId++;
		return new Promise((resolve, reject) => {
			waitingById.set(id, { resolve, reject });
			port.postMessage({ jsonrpc: "2.0", id, method, params });
		});
	}

	/** MCP's handshake, which every tool call waits for. */
	const handshake = sendRequest("initialize", {
		protocolVersion: "2025-06-18",
		capabilities: {},
		clientInfo: { name: "xsocial-extension", version: chrome.runtime.getManifest().version },
	}).then(() => port.postMessage({ jsonrpc: "2.0", method: "notifications/initialized" }));
	// A failed handshake is reported by the calls that await it; this only keeps it from also
	// surfacing as an unhandled rejection.
	handshake.catch(() => undefined);

	/**
	 * Calls the app's tool `name` and returns its structured result. A tool that fails answers
	 * with `isError` and the reason as text, which becomes the error here.
	 */
	async function callTool(name: string, args: object): Promise<unknown> {
		await handshake;
		const answer = CallResultSchema.parse(
			await sendRequest("tools/call", { name, arguments: args }),
		);
		if (answer.isError) {
			const reason = answer.content?.find((part) => part.text !== undefined)?.text;
			throw new Error(reason ?? `${name} failed`);
		}
		return answer.structuredContent;
	}

	return {
		closed: () => closedError !== null,
		// Chrome reports no `onDisconnect` to the side that disconnects, so it is marked here.
		close: () => {
			port.disconnect();
			closedError = new Error("The connection to the Xsocial app was closed.");
		},
		checkVersion: async () => {
			const version = chrome.runtime.getManifest().version;
			return VersionsSchema.parse(await callTool("check_extension", { version }));
		},
		listLeads: async (query) => PageSchema.parse(await callTool("list_leads", query)),
		findLead: async (profile) => FoundSchema.parse(await callTool("find_lead", { profile })).lead,
		addLead: async (person) => {
			const added = await addLeads([person]);
			const lead = added.leads.at(0);
			if (!lead) throw new Error("The Xsocial app did not recognise this page as a profile.");
			return lead;
		},
		addLeads,
		archiveLead: async (leadId) =>
			ArchivedCountSchema.parse(await callTool("archive_leads", { leads: [leadId] })).archived ===
			1,
		unarchiveLead: async (leadId) =>
			UnarchivedCountSchema.parse(await callTool("unarchive_leads", { leads: [leadId] }))
				.unarchived === 1,
		removeLead: async (leadId) =>
			RemovedSchema.parse(await callTool("remove_lead", { lead: leadId })).removed,
		findCompany: async (page) =>
			FoundCompanySchema.parse(await callTool("find_company", { page })).company,
		followCompany: async (page) => FollowedSchema.parse(await callTool("follow_company", { page })),
		companies: async (search) =>
			CompanyPageSchema.parse(
				await callTool("list_companies", { filter: { search }, limit: COMPANIES_PAGE }),
			).companies,
		companyLeads: async (companyId, cursor) =>
			CompanyLeadsSchema.parse(
				await callTool("list_company_leads", { id: companyId, cursor, limit: COMPANIES_PAGE }),
			),
		linkLeads: async (companyId, leads) =>
			LinkedSchema.parse(await callTool("link_leads_to_company", { companyId, leads })).linked,
		unlinkLeads: async (companyId, leads) =>
			UnlinkedSchema.parse(await callTool("unlink_leads_from_company", { companyId, leads }))
				.unlinked,
		leadCompanies: async (leadId) =>
			CompanyListSchema.parse(await callTool("list_lead_companies", { leadId })).companies,
		listBlocklist: async () => BlocklistSchema.parse(await callTool("list_blocklist", {})).blocked,
		block: async (profiles) =>
			BlockedAddedSchema.parse(await callTool("block_profiles", { profiles })),
		unblock: async (profile) =>
			RemovedSchema.parse(await callTool("unblock_profile", { profile })).removed,
		review: async (importance, cursor) =>
			CardPageSchema.parse(await callTool("review", { importance, cursor, limit: REVIEW_PAGE })),
		countToReview: async () => ToReviewSchema.parse(await callTool("count_to_review", {})),
		snoozed: async (cursor) =>
			CardPageSchema.parse(await callTool("list_snoozed", { cursor, limit: REVIEW_PAGE })),
		snoozeActivity: async (activityId) =>
			ActivityCardSchema.parse(await callTool("snooze_activity", { activityId })),
		wakeActivity: async (activityId) =>
			ActivityCardSchema.parse(await callTool("wake_activity", { activityId })),
		settleActivity: async (activityId) =>
			ActivityCardSchema.parse(await callTool("settle_activity", { activityId })),
		scheduleEngagement: async (request) =>
			ActivityCardSchema.parse(await callTool("schedule_engagement", request)),
		archived: async (cursor) =>
			CardPageSchema.parse(await callTool("list_archived", { cursor, limit: REVIEW_PAGE })),
		archiveActivity: async (activityId) =>
			ActivityCardSchema.parse(await callTool("archive_activity", { activityId })),
		unarchiveActivity: async (activityId) =>
			ActivityCardSchema.parse(await callTool("unarchive_activity", { activityId })),
		deleteActivity: async (activityId) =>
			ActivityCardSchema.parse(await callTool("delete_activity", { activityId })),
		recordEngaged: async (engaged) =>
			RecordedSchema.parse(await callTool("record_by_hand_on_activity", engaged)).activities,
		recordResponse: async (notified) =>
			RecordedSchema.parse(await callTool("record_response", notified)).activities,
		recordProfileViews: async (viewers) =>
			ViewersSchema.parse(await callTool("record_profile_views", { viewers })).leads,
		profileViewers: async (profiles) =>
			ViewersSchema.parse(await callTool("profile_viewers", { profiles })).leads,
		completeReplies: async (replies) =>
			RecordedSchema.parse(await callTool("complete_replies", { replies })).activities,
		activitiesForComments: async (commentUrns) =>
			ReviewSchema.parse(await callTool("activities_for_comments", { commentUrns })).activities,
		proposal: async (proposalId) =>
			ProposalCardSchema.parse(await callTool("get_proposal", { proposalId })),
		chats: async () => ChatsSchema.parse(await callTool("list_chats", {})).chats,
		startChat: async () => ChatSchema.parse(await callTool("start_chat", {})),
		chat: async (chatId) => OpenedSchema.parse(await callTool("get_chat", { chatId })).chat,
		chatChanges: async (chatId, since) =>
			ChangesOfChatSchema.parse(await callTool("get_chat_changes", { chatId, since })).changes,
		sendMessage: async (message) => MessageSchema.parse(await callTool("send_message", message)),
		messageImage: async (imageId) =>
			MessageImageSchema.parse(await callTool("get_message_image", { imageId })),
		deleteChat: async (chatId) =>
			DeletedSchema.parse(await callTool("delete_chat", { chatId })).deleted,
		openMessageFile: async (file) => {
			DoneSchema.parse(await callTool("open_message_file", file));
		},
		searchReferences: async (search) =>
			ReferencePageSchema.parse(await callTool("search_references", search)),
		recordVisits: async (visits) =>
			RecordedVisitsSchema.parse(await callTool("record_visits", { visits })).recorded,
		recordConnections: async (readings) =>
			RecordedReadingsSchema.parse(await callTool("record_connections", { readings })).recorded,
		leadStage: async (leadId) =>
			LeadStageSchema.parse(await callTool("get_lead_stage", { leadId })),
		setLeadMark: async (leadId, mark) => {
			DoneSchema.parse(await callTool("set_lead_marks", { leadIds: [leadId], mark }));
		},
		clearLeadMark: async (leadId, mark) => {
			DoneSchema.parse(await callTool("clear_lead_marks", { leadIds: [leadId], mark }));
		},
		leadsToConnect: async (cursor) =>
			PageSchema.parse(await callTool("list_leads_to_connect", { cursor })),
		countVisits: async () => MemberVisitsSchema.parse(await callTool("count_visits", {})),
		setLinkedinPlan: async (plan) => {
			DoneSchema.parse(await callTool("set_linkedin_plan", { plan }));
		},
	};

	async function addLeads(people: Seen[]): Promise<Added> {
		const profiles = people.map((person) => person.profile);
		return AddedSchema.parse(await callTool("add_leads", { profiles, details: people }));
	}
}
