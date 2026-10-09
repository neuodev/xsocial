import { invoke } from "@tauri-apps/api/core";
import { safeAsync } from "@xsocial/common";
import { z } from "zod";

// The native side's commands (src-tauri/src/commands.rs), one function each. Every answer is
// parsed with a strict schema mirroring the Rust struct it comes from, so a field renamed on one
// side fails loudly here instead of rendering as undefined.

export const KINDS = ["post", "comment", "reaction"] as const;
export const RUN_STATUSES = ["running", "succeeded", "partial", "failed"] as const;
export const SOURCES = ["posts", "comments", "reactions"] as const;
export const SCRAPE_STATUSES = ["running", "succeeded", "failed"] as const;

export const LeadSchema = z.strictObject({
	id: z.string(),
	linkedinUrl: z.string(),
	name: z.string().nullable(),
	createdAt: z.int(),
	removedAt: z.int().nullable(),
});

export type Lead = z.infer<typeof LeadSchema>;

const AddedSchema = z.strictObject({
	leads: z.array(LeadSchema),
	rejected: z.array(z.string()),
});

export type Added = z.infer<typeof AddedSchema>;

const TargetSchema = z.strictObject({
	url: z.string(),
	text: z.string().nullable(),
	author: z.string().nullable(),
});

export const ActivitySchema = z.strictObject({
	id: z.string(),
	leadId: z.string(),
	leadName: z.string().nullable(),
	leadUrl: z.string(),
	kind: z.enum(KINDS),
	url: z.string(),
	text: z.string().nullable(),
	occurredAt: z.int().nullable(),
	target: TargetSchema.nullable(),
	createdAt: z.int(),
});

export type Activity = z.infer<typeof ActivitySchema>;
export type Kind = Activity["kind"];

const FeedPageSchema = z.strictObject({
	activities: z.array(ActivitySchema),
	next: z.string().nullable(),
});

export type FeedPage = z.infer<typeof FeedPageSchema>;

// Which activities the feed shows; null widens it. `from` is the previous page's `next`.
export type FeedQuery = { kind: Kind | null; leadId: string | null; from: string | null };

export const RunSchema = z.strictObject({
	id: z.string(),
	trigger: z.enum(["scheduled", "manual"]),
	slot: z.string().nullable(),
	status: z.enum(RUN_STATUSES),
	startedAt: z.int(),
	finishedAt: z.int().nullable(),
});

export type Run = z.infer<typeof RunSchema>;

const StatusSchema = z.strictObject({
	running: RunSchema.nullable(),
	recent: z.array(RunSchema),
	nextRunAt: z.int().nullable(),
	hasToken: z.boolean(),
	launchAtLogin: z.boolean(),
});

export type Status = z.infer<typeof StatusSchema>;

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

// Calls a command and parses its answer. A command that fails rejects with its message.
async function call<T>(schema: z.ZodType<T>, command: string, args?: Record<string, unknown>) {
	return schema.parse(await invoke(command, args));
}

export const api = {
	leads: () => call(z.array(LeadSchema), "leads"),
	addLeads: (text: string) => call(AddedSchema, "add_leads", { text }),
	removeLead: (id: string) => call(z.boolean(), "remove_lead", { id }),
	feed: (query: FeedQuery) => call(FeedPageSchema, "feed", { query }),
	status: () => call(StatusSchema, "status"),
	scrapes: (runId: string) => call(z.array(ScrapeSchema), "scrapes", { runId }),
	runNow: () => call(z.null(), "run_now"),
	setApifyToken: (token: string) => call(z.null(), "set_apify_token", { token }),
	setLaunchAtLogin: (enabled: boolean) => call(z.null(), "set_launch_at_login", { enabled }),
	openLinkedin: (url: string) => call(z.null(), "open_linkedin", { url }),
};

// Runs a command for a button: null when it worked, otherwise the message to show, e.g.
// "add your Apify API token in Settings first".
export async function attempt(action: () => Promise<unknown>): Promise<string | null> {
	const result = await safeAsync(action);
	return result.error()?.message ?? null;
}
