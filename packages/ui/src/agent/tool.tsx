import { type Edited, EditedSchema, type Message, safe } from "@xsocial/common";
import { cva } from "class-variance-authority";
import { Check, ChevronRight, X } from "lucide-react";
import { useState } from "react";

import { Diff } from "@/agent/diff";
import { Json } from "@/json";

/**
 * What each of the app's tools did, as the chat says it, in the past tense: `add_issue` shows as
 * "Added an issue". Every tool needs one: the app's `labels_every_tool` test (mcp.rs) fails for a
 * tool missing here.
 */
const LABEL_BY_TOOL = new Map([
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
	["set_posts_per_lead", "Changed the posts per lead"],
	["set_priority_tags", "Ranked the tags"],
	["list_proposals", "Read the suggestions"],
	["get_proposal", "Opened a suggestion"],
	["get_activity_proposal", "Opened a suggestion"],
	["set_model", "Changed the AI model"],
	["set_effort", "Changed how hard the AI thinks"],
	["retry_proposal", "Retried suggestions"],
	["cancel_proposals", "Cancelled suggestions"],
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
	["archive_activities", "Archived activities"],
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
	["edit_idea", "Edited an idea"],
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
	["get_asset_link", "Made a link to a file"],
	["remove_asset", "Removed a file"],
	["list_publications", "Read the posts"],
	["get_publication", "Opened a post"],
	["draft_publication", "Drafted a post"],
	["update_publication", "Changed a draft"],
	["edit_publication", "Edited a draft"],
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
	// The account, the org and the app's settings.
	["get_account", "Checked your account"],
	["list_org_members", "Read the org's members"],
	["update_account", "Changed your details"],
	["set_picture", "Set your picture"],
	["set_default_owner", "Changed who gets new leads"],
	["set_advanced", "Changed the advanced views"],
	["set_auto_run", "Changed the automatic runs"],
	["end_run", "Ended a run"],
	["get_analytics", "Read how engagement went"],
	// Leads: archived, given to a member, blocked.
	["archive_leads", "Archived leads"],
	["unarchive_leads", "Unarchived leads"],
	["list_archived_leads", "Read the archived leads"],
	["assign_leads", "Gave leads to a member"],
	["block_profiles", "Blocked profiles"],
	["unblock_profile", "Unblocked a profile"],
	["list_blocklist", "Read the blocklist"],
	// Activities: counted, ranked, tagged, snoozed, archived.
	["count_activity", "Counted the activity by importance"],
	["count_to_review", "Counted what is to review"],
	["get_importance_levels", "Read what each importance means"],
	["set_importance_levels", "Changed what each importance means"],
	["list_tags", "Read the tags"],
	["add_tag", "Added a tag"],
	["update_tag", "Changed a tag"],
	["remove_tag", "Removed a tag"],
	["view_activity_media", "Looked at an activity's images"],
	["get_proposal_transcript", "Read how a suggestion was written"],
	["snooze_activity", "Snoozed an activity"],
	["wake_activity", "Woke a snoozed activity"],
	["list_snoozed", "Read the snoozed activities"],
	["archive_activity", "Archived an activity"],
	["unarchive_activity", "Unarchived an activity"],
	["list_archived", "Read the archived activities"],
	["delete_activity", "Deleted an activity"],
	// What happened on LinkedIn: responses to your comments, what you did by hand, profile views.
	["activities_for_comments", "Found the activities your comments are on"],
	["complete_replies", "Completed the replies to your comments"],
	["record_response", "Recorded a response to your comment"],
	["list_responses", "Read the responses to your comments"],
	["record_by_hand_on_activity", "Recorded what you did by hand"],
	["record_profile_views", "Recorded who viewed your profile"],
	["list_profile_views", "Read who viewed your profile"],
	["profile_viewers", "Checked which leads viewed your profile"],
	// The LinkedIn pages your account viewed, against your plan's limits.
	["record_visits", "Recorded the LinkedIn pages you viewed"],
	["count_visits", "Counted the profiles you viewed"],
	["count_member_visits", "Counted a member's profile views"],
	["set_linkedin_plan", "Changed your LinkedIn plan"],
	// Each lead's stage, its connections and marks, and the stage settings.
	["get_lead_stage", "Read a lead's stage"],
	["record_connections", "Recorded who you're connected with"],
	["set_lead_marks", "Marked leads"],
	["clear_lead_marks", "Took leads' marks back"],
	["list_leads_to_connect", "Listed your leads to connect with"],
	["get_stage_rule", "Read the stage settings"],
	["preview_stage_rule", "Previewed the stage settings"],
	["set_stage_rule", "Changed the stage settings"],
	// Sending on LinkedIn.
	["set_scheduling", "Changed scheduling"],
	["set_auto_react", "Changed reacting on its own"],
	["set_auto_repost", "Changed reposting on its own"],
	["set_daily_limit", "Changed the daily limit per lead"],
	["set_mock_publora", "Changed the mocked Publora"],
	["set_channel_owner", "Changed whose a channel is"],
	// Comments on ideas.
	["list_idea_comments", "Read an idea's comments"],
	["comment_on_idea", "Commented on an idea"],
	["update_idea_comment", "Edited a comment on an idea"],
	["remove_idea_comment", "Removed a comment on an idea"],
	// Issues, their labels and comments, projects, and the pull requests carrying them out.
	["list_issues", "Read the issues"],
	["get_issue", "Opened an issue"],
	["add_issue", "Added an issue"],
	["update_issue", "Changed an issue"],
	["edit_issue", "Edited an issue"],
	["remove_issue", "Removed an issue"],
	["list_issue_labels", "Read the issue labels"],
	["add_issue_label", "Added an issue label"],
	["rename_issue_label", "Renamed an issue label"],
	["remove_issue_label", "Removed an issue label"],
	["list_issue_comments", "Read an issue's comments"],
	["comment_on_issue", "Commented on an issue"],
	["update_issue_comment", "Edited a comment on an issue"],
	["remove_issue_comment", "Removed a comment on an issue"],
	["list_projects", "Read the projects"],
	["get_project", "Opened a project"],
	["add_project", "Added a project"],
	["update_project", "Changed a project"],
	["edit_project", "Edited a project"],
	["remove_project", "Removed a project"],
	["list_companies", "Read the companies"],
	["get_company", "Read a company"],
	["find_company", "Looked for a company"],
	["follow_company", "Followed a company"],
	["look_up_company", "Looked up a company"],
	["get_company_item", "Read a company's LinkedIn data"],
	["assign_company", "Assigned a company"],
	["remove_company", "Removed a company"],
	["list_company_leads", "Read a company's leads"],
	["link_leads_to_company", "Linked leads to a company"],
	["unlink_leads_from_company", "Unlinked leads from a company"],
	["list_lead_companies", "Read a lead's companies"],
	["list_subject_tags", "Read the lead or company tags"],
	["add_subject_tag", "Added a tag"],
	["update_subject_tag", "Changed a tag"],
	["remove_subject_tag", "Removed a tag"],
	["tag_leads", "Tagged leads"],
	["tag_companies", "Tagged companies"],
	["list_publora_keys", "Read the Publora keys"],
	["add_publora_key", "Added a Publora key"],
	["update_publora_key", "Changed a Publora key"],
	["remove_publora_key", "Removed a Publora key"],
	["sync_publora_key", "Refreshed a Publora key"],
	["list_publora_accounts", "Read the social accounts"],
	["set_publora_account_owner", "Set whose an account is"],
	["search_pull_requests", "Searched the pull requests"],
	["list_issue_pull_requests", "Read an issue's pull requests"],
	["link_pull_request", "Linked a pull request"],
	["unlink_pull_request", "Unlinked a pull request"],
	["start_pull_request_diff", "Started a pull request's diff"],
	["list_pull_request_diffs", "Read a pull request's diffs"],
	["read_diff", "Read a diff"],
	["read_diff_files", "Read a diff's files"],
	["list_viewed_diff_files", "Read the files you viewed"],
	["mark_diff_files_viewed", "Marked files viewed"],
	["read_repository_file", "Read a repository's file"],
	["list_pull_request_files", "Read a pull request's files"],
	["read_diff_progress", "Read how far a diff is"],
	["list_pull_request_annotations", "Read a pull request's annotations"],
	["annotate_pull_request", "Annotated a pull request"],
	["edit_annotation", "Edited an annotation"],
	["resolve_annotation", "Resolved an annotation"],
	["remove_annotation", "Removed an annotation"],
	["reply_to_annotation", "Replied to an annotation"],
	["edit_annotation_reply", "Edited a reply"],
	["remove_annotation_reply", "Removed a reply"],
	// GitHub.
	["list_repositories", "Read the GitHub repositories"],
	["add_repository", "Added a GitHub repository"],
	["update_repository", "Changed a GitHub repository"],
	["remove_repository", "Removed a GitHub repository"],
	["list_repository_layers", "Read a repository's layers"],
	["add_repository_layer", "Added a repository layer"],
	["update_repository_layer", "Changed a repository layer"],
	["edit_repository_layer", "Edited a repository layer"],
	["remove_repository_layer", "Removed a repository layer"],
	["set_github_token", "Saved the GitHub token"],
	["query_github", "Asked GitHub"],
	// Skills.
	["list_skills", "Read the skills"],
	["use_skill", "Opened a skill"],
	["read_skill_file", "Read a skill's file"],
	["create_skill", "Created a skill"],
	["import_skill", "Imported a skill from GitHub"],
	["update_skill", "Rewrote a skill"],
	["set_skill_enabled", "Turned a skill on or off"],
	["remove_skill", "Removed a skill"],
	// Chats, which the extension's panel runs through the app.
	["start_chat", "Started a chat"],
	["list_chats", "Read the chats"],
	["get_chat", "Opened a chat"],
	["get_chat_changes", "Read what changed in a chat"],
	["send_message", "Wrote in a chat"],
	["delete_chat", "Deleted a chat"],
	["get_message_image", "Opened an image from a message"],
	["open_message_file", "Opened a file from a message"],
	["search_references", "Searched what to reference"],
	// Tools the strategy had before, in the chats that called them.
	["get_strategy", "Read the org's strategy"],
	["update_strategy", "Changed the org's strategy"],
	["draft_strategy", "Drafted the org's strategy"],
	["get_strategy_versions", "Read the org's strategy history"],
	["update_member_strategy", "Changed your strategy"],
	["get_brief", "Read the brief"],
	["check_text", "Checked the text against the strategy"],
]);

/**
 * Finds what the chat says a tool did. A tool the app no longer has, whose label wasn't kept,
 * shows as its name instead.
 *
 * `add_issue` → "Added an issue"; `list_drafts`, never a tool here → "list_drafts".
 */
function findToolLabel(tool: string): string {
	const toolLabel = LABEL_BY_TOOL.get(tool);
	if (toolLabel === undefined) return tool;
	return toolLabel;
}

/** The classes of the chevron after a call's label, turned to point down while it is open. */
const chevron = cva("size-3.5 transition-transform", {
	variants: { open: { true: "rotate-90", false: "" } },
});

/**
 * Shows a tool the agent called, as one quiet line: its status (a pulsing dot while it runs, a
 * check once done, a cross if it failed) and what it did.
 *
 * It opens to what the agent gave it and what it returned, so the user can see exactly what
 * was done on their behalf, and why a call failed. An edit to a text (edit_issue,
 * edit_publication…) shows what it changed under it at once, as a diff (diff.tsx), as Zed's
 * agent shows its edits to a file.
 */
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
				<span>{findToolLabel(message.text)}</span>
				<ChevronRight aria-hidden="true" className={chevron({ open })} />
			</button>
			<Changes message={message} />
			<Details open={open} message={message} />
		</div>
	);
}

/**
 * Shows what an edit tool changed, once it is done: its answer's hunks, as a diff. It shows
 * nothing for any other tool, or for a call still running or failed.
 */
function Changes({ message }: { message: Message }) {
	const edited = parseEdited(message);
	if (edited === null || edited.hunks.length === 0) return null;
	return <Diff hunks={edited.hunks} />;
}

/**
 * Parses an edit tool's answer into its changes (core's `Edited`). Returns null for any other
 * answer, and for a call not done.
 *
 *     '{"hunks":[{"line":2,"lines":[…]}]}' → { hunks: [{ line: 2, … }] };  '{"id":"i1"}' → null
 */
export function parseEdited(message: Pick<Message, "toolOutput" | "toolStatus">): Edited | null {
	if (message.toolStatus !== "done" || message.toolOutput === null) return null;
	const editedAnswer = EditedSchema.safeParse(parseReturned(message.toolOutput));
	if (!editedAnswer.success) return null;
	return editedAnswer.data;
}

/** Shows where a call stands, as the icon before its label: running, failed or done. */
function Status({ status }: { status: Message["toolStatus"] }) {
	if (status === "running") return <Running />;
	if (status === "failed") return <X aria-label="Failed" className="size-3.5 text-error" />;
	return <Check aria-label="Done" className="size-3.5 text-link" />;
}

/** Shows a call still running: a dot pulsing in the icon's square, named for screen readers. */
function Running() {
	return (
		<span className="flex size-3.5 items-center justify-center">
			<span className="size-2 animate-pulse rounded-full bg-link" />
			<span className="sr-only">Running</span>
		</span>
	);
}

/**
 * Shows the call opened: what the agent gave the tool and what it returned, as one tree in the
 * app's JSON viewer (json.tsx). Two levels are open, and it scrolls past a screen's worth rather
 * than flooding the chat.
 *
 *     ▾ { input: { status: "published" }, output: { publications: [ ▸ 3 items ], next: null } }
 */
function Details({ open, message }: { open: boolean; message: Message }) {
	if (!open) return null;
	return (
		<div className="ms-5 max-h-96 overflow-auto rounded-sm bg-hairline-soft p-2">
			<Json value={buildCall(message)} open={2} />
		</div>
	);
}

/**
 * Builds one object of a call: what the agent gave the tool, and what it returned.
 *
 * - What it returned is parsed as JSON when it is; an error is often plain text.
 * - It goes under `output`, or under `error` when the call failed, so what went wrong reads as
 *   such.
 * - There is neither while the call runs, nor for a call recorded before the app kept what
 *   tools return.
 *
 * | input                 | status  | returned              | shown                                          |
 * | --------------------- | ------- | --------------------- | ---------------------------------------------- |
 * | `{status: published}` | done    | `{"publications":[]}` | `{ input: {…}, output: { publications: [] } }` |
 * | `{positioning: {…}}`  | failed  | `The category is at…` | `{ input: {…}, error: "The category is at…" }` |
 * | `{}`                  | running | none yet              | `{ input: {} }`                                |
 */
export function buildCall(message: Pick<Message, "toolInput" | "toolOutput" | "toolStatus">): {
	input: unknown;
	output?: unknown;
	error?: unknown;
} {
	if (message.toolOutput === null) return { input: message.toolInput };
	const returned = parseReturned(message.toolOutput);
	if (message.toolStatus === "failed") return { input: message.toolInput, error: returned };
	return { input: message.toolInput, output: returned };
}

/**
 * Parses what a tool returned as JSON when it is, and leaves it as its text otherwise.
 *
 *     '{"next":null}' → { next: null }; "no such proposal" → "no such proposal"
 */
function parseReturned(returned: string): unknown {
	const parsedJson = safe(() => JSON.parse(returned));
	if (parsedJson.errored()) return returned;
	return parsedJson.unwrap();
}
