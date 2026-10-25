import { type Message, safe } from "@xsocial/common";
import { cx } from "class-variance-authority";
import { Check, ChevronRight, X } from "lucide-react";
import { useState } from "react";

import { Json } from "@/json";

// What each of the app's tools does, as the chat says it.
const LABELS = new Map([
	["get_status", "Checked where things stand"],
	["list_leads", "Read your leads"],
	["count_leads", "Counted your leads by tier"],
	["get_lead_profile", "Read a lead's profile"],
	["add_leads", "Added leads"],
	["remove_lead", "Removed a lead"],
	["get_activity", "Read the activity"],
	["get_activity_item", "Read an activity in full"],
	["list_lead_activities", "Read a lead's activities"],
	["list_runs", "Read the runs"],
	["get_run", "Read a run"],
	["list_run_checks", "Read a run's checks"],
	["run_now", "Started a run"],
	["set_apify_token", "Saved the Apify token"],
	["set_launch_at_login", "Changed starting at login"],
	["get_usage", "Read the Apify usage"],
	["get_coverage", "Read how far the budget goes"],
	["get_costs", "Read what your leads cost"],
	["set_collect_comments", "Changed collecting comments"],
	["set_run_budget", "Changed the budget per run"],
	["set_priority_tags", "Ranked the tags"],
	["list_proposals", "Read the suggestions"],
	["get_proposal", "Opened a suggestion"],
	["get_activity_proposal", "Opened a suggestion"],
	["set_model", "Changed the AI model"],
	["set_effort", "Changed how hard the AI thinks"],
	["retry_proposal", "Retried suggestions"],
	["revise_proposal", "Rewrote the suggestions"],
	["suggest_proposal", "Changed the recommended action"],
	["review", "Read what is to review"],
	["settle_activity", "Settled an activity"],
	["set_activity_importance", "Changed an activity's importance"],
	["set_activity_tags", "Changed an activity's tags"],
	["research_profile", "Researched a profile"],
	["schedule_engagement", "Scheduled an engagement"],
	["list_schedules", "Read the schedules"],
	["retry_schedule", "Retried a schedule"],
	["cancel_schedule", "Cancelled a schedule"],
	["schedule_activities", "Scheduled activities"],
	["settle_activities", "Settled activities"],
	["snooze_activities", "Snoozed activities"],
	["cancel_schedules", "Cancelled schedules"],
	["retry_schedules", "Retried schedules"],
	["record_engagement", "Recorded an engagement"],
	["list_engagements", "Read the engagements"],
	["delete_engagement", "Deleted an engagement"],
	["find_lead", "Looked up a lead"],
	["remove_leads", "Removed leads"],
	["check_for_update", "Checked for an update"],
	["install_update", "Installed an update"],
	["get_logs", "Read the app's log"],
	["set_publora_key", "Saved the Publora key"],
	["list_publora_connections", "Read the Publora accounts"],
	["set_publora_platform", "Changed the Publora account"],
	["get_knowledge", "Read what the app knows about you"],
	["set_instructions", "Changed your instructions"],
	["add_knowledge_folder", "Added a folder"],
	["remove_knowledge_folder", "Removed a folder"],
	["add_knowledge_file", "Added a file"],
	["remove_knowledge_file", "Removed a file"],
	["add_link", "Added a link"],
	["refresh_link", "Refreshed a link"],
	["remove_link", "Removed a link"],
	["check_extension", "Checked the Chrome extension"],
	["download_chrome_extension", "Downloaded the Chrome extension"],
	["get_lead_notes", "Read the notes"],
	["add_lead_note", "Saved a note"],
	["update_lead_note", "Rewrote a note"],
	["remove_lead_note", "Removed a note"],
	["read_page", "Looked at the page"],
	["read_page_text", "Read the page"],
	["list_page_links", "Read the page's links"],
	["grep_page", "Searched the page"],
	["read_page_html", "Read the page's HTML"],
	["list_channels", "Read the channels"],
	["get_channel_stats", "Read a channel's totals"],
	["list_ideas", "Read the ideas"],
	["get_idea", "Opened an idea"],
	["add_idea", "Added an idea"],
	["update_idea", "Changed an idea"],
	["move_idea", "Moved an idea"],
	["remove_idea", "Removed an idea"],
	["list_idea_groups", "Read the idea groups"],
	["add_idea_group", "Added an idea group"],
	["rename_idea_group", "Renamed an idea group"],
	["reorder_idea_groups", "Reordered the idea groups"],
	["remove_idea_group", "Removed an idea group"],
	["list_content_tags", "Read the content tags"],
	["add_content_tag", "Added a content tag"],
	["rename_content_tag", "Renamed a content tag"],
	["remove_content_tag", "Removed a content tag"],
	["list_refs", "Read the refs"],
	["get_ref", "Opened a ref"],
	["read_ref", "Read a ref"],
	["add_refs", "Saved refs"],
	["update_ref", "Changed a ref"],
	["set_ref_note", "Noted a ref"],
	["tag_ref", "Tagged a ref"],
	["remove_ref", "Removed a ref"],
	["list_assets", "Read the library"],
	["get_asset", "Opened a file"],
	["view_asset", "Looked at a file"],
	["add_asset", "Added a file to the library"],
	["update_asset", "Changed a file's details"],
	["download_asset", "Downloaded a file"],
	["remove_asset", "Removed a file"],
	["list_publications", "Read the posts"],
	["get_publication", "Opened a post"],
	["draft_publication", "Drafted a post"],
	["update_publication", "Changed a draft"],
	["add_publication_medium", "Put a file in a post"],
	["remove_publication_medium", "Took a file off a post"],
	["check_publication", "Checked a post against its platforms"],
	["schedule_publication", "Scheduled a post"],
	["publish_now", "Published a post"],
	["unschedule_publication", "Took a post back to draft"],
	["delete_publication", "Deleted a post"],
	["get_publication_metrics", "Read how a post did"],
	["get_content_insights", "Read the insights"],
	["get_org_strategy", "Read the org's strategy"],
	["get_org_strategy_draft", "Read the org's strategy draft"],
	["update_org_strategy_draft", "Updated the org's strategy draft"],
	["set_org_strategy_item", "Updated an item in the org's strategy draft"],
	["remove_org_strategy_item", "Removed an item from the org's strategy draft"],
	["discard_org_strategy_draft", "Discarded the org's strategy draft"],
	["publish_org_strategy", "Published the org's strategy"],
	["get_org_strategy_versions", "Read the org's strategy history"],
	["delete_org_strategy_version", "Deleted a version of the org's strategy"],
	["get_member_strategy", "Read a member's strategy"],
	["get_member_strategy_draft", "Read your strategy draft"],
	["update_member_strategy_draft", "Updated your strategy draft"],
	["set_member_strategy_item", "Updated an item in your strategy draft"],
	["remove_member_strategy_item", "Removed an item from your strategy draft"],
	["discard_member_strategy_draft", "Discarded your strategy draft"],
	["publish_member_strategy", "Published your strategy"],
	["get_member_strategy_versions", "Read your strategy's history"],
	["delete_member_strategy_version", "Deleted a version of your strategy"],
	// Tools the strategy had before, in the chats that called them.
	["get_strategy", "Read the org's strategy"],
	["update_strategy", "Changed the org's strategy"],
	["draft_strategy", "Drafted the org's strategy"],
	["get_strategy_versions", "Read the org's strategy history"],
	["update_member_strategy", "Changed your strategy"],
	["get_brief", "Read the brief"],
	["check_text", "Checked the text against the strategy"],
]);

// A tool's label; a tool added to the app without one shows by its name until it gets one.
function label(tool: string): string {
	const known = LABELS.get(tool);
	if (known === undefined) return tool;
	return known;
}

// A tool the agent called, as one quiet line: its status (a pulsing dot while it runs, a check
// once done, a cross if it failed) and what it did. It opens to what the agent gave it and what
// it returned, so the user can see exactly what was done on their behalf, and why a call failed.
export function ToolCall({ message }: { message: Message }) {
	const [open, setOpen] = useState(false);
	return (
		<div className="flex flex-col gap-1">
			<button
				type="button"
				aria-expanded={open}
				className="flex cursor-pointer items-center gap-2 self-start text-body-sm text-mute hover:text-ink"
				onClick={() => setOpen(!open)}
			>
				<Status status={message.toolStatus} />
				<span>{label(message.text)}</span>
				<ChevronRight
					aria-hidden="true"
					className={cx("size-3.5 transition-transform", { "rotate-90": open })}
				/>
			</button>
			<Details open={open} message={message} />
		</div>
	);
}

function Status({ status }: { status: Message["toolStatus"] }) {
	if (status === "running") {
		return (
			<span className="flex size-3.5 items-center justify-center">
				<span className="size-2 animate-pulse rounded-full bg-link" />
				<span className="sr-only">Running</span>
			</span>
		);
	}
	if (status === "failed") {
		return <X aria-label="Failed" className="size-3.5 text-error" />;
	}
	return <Check aria-label="Done" className="size-3.5 text-link" />;
}

// The call opened: what the agent gave the tool and what it returned, as one tree in the app's
// JSON viewer (json.tsx), two levels open, scrolling past a screen's worth rather than flooding
// the chat.
//
//   ▾ { input: { status: "published" }, output: { publications: [ ▸ 3 items ], next: null } }
function Details({ open, message }: { open: boolean; message: Message }) {
	if (!open) return null;
	return (
		<div className="ms-5 max-h-96 overflow-auto rounded-sm bg-hairline-soft p-2">
			<Json value={callOf(message)} open={2} />
		</div>
	);
}

// A call as one object: what the agent gave the tool, and what it returned, read as JSON when it
// is (an error is often plain text), under `output`, or under `error` when the call failed, so
// what went wrong reads as such; neither while it runs, or for a call recorded before the app
// kept what tools return.
//
// | input                  | status  | returned              | shown                                         |
// | ---------------------- | ------- | --------------------- | --------------------------------------------- |
// | `{status: published}`  | done    | `{"publications":[]}` | `{ input: {…}, output: { publications: [] } }` |
// | `{positioning: {…}}`   | failed  | `The category is at…` | `{ input: {…}, error: "The category is at…" }` |
// | `{}`                   | running | none yet              | `{ input: {} }`                               |
export function callOf(message: Pick<Message, "toolInput" | "toolOutput" | "toolStatus">): {
	input: unknown;
	output?: unknown;
	error?: unknown;
} {
	if (message.toolOutput === null) return { input: message.toolInput };
	const returned = readOf(message.toolOutput);
	if (message.toolStatus === "failed") return { input: message.toolInput, error: returned };
	return { input: message.toolInput, output: returned };
}

// What a tool returned, as JSON when it is, else as its text.
//
//   '{"next":null}' → { next: null }; "no such proposal" → "no such proposal"
function readOf(returned: string): unknown {
	const parsed = safe(() => JSON.parse(returned));
	if (parsed.errored()) return returned;
	return parsed.unwrap();
}
