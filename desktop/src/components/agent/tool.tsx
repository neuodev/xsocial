import { Check, ChevronRight, X } from "lucide-react";
import { useState } from "react";

import type { Message } from "@/api";

// What each of the app's tools does, as the chat says it.
const LABELS = new Map([
	["get_status", "Checked where things stand"],
	["list_leads", "Read your leads"],
	["add_leads", "Added leads"],
	["remove_lead", "Removed a lead"],
	["get_activity", "Read the activity"],
	["get_activity_item", "Read an activity in full"],
	["mark_activities_seen", "Marked activity as seen"],
	["get_run", "Read a run"],
	["run_now", "Started a run"],
	["set_apify_token", "Saved the Apify token"],
	["set_launch_at_login", "Changed starting at login"],
	["get_usage", "Read the Apify usage"],
	["set_collect_comments", "Changed collecting comments"],
	["set_budget", "Changed a budget"],
	["list_proposals", "Read the suggestions"],
	["get_proposal", "Opened a suggestion"],
	["get_activity_proposal", "Opened a suggestion"],
	["approve_proposal", "Approved a comment"],
	["decline_proposal", "Declined suggestions"],
	["retry_proposal", "Retried suggestions"],
	["revise_proposal", "Rewrote the suggestions"],
	["suggest_proposal", "Changed the recommended action"],
	["get_lead_feedback", "Read the notes"],
	["add_lead_feedback", "Saved a note"],
	["update_lead_feedback", "Rewrote a note"],
	["remove_lead_feedback", "Removed a note"],
]);

// A tool's label; a tool added to the app without one shows by its name until it gets one.
function label(tool: string): string {
	const known = LABELS.get(tool);
	if (known === undefined) return tool;
	return known;
}

// A tool the agent called, as one quiet line: its status (a pulsing dot while it runs, a check
// once done, a cross if it failed) and what it did. It opens to what the agent gave it, so the
// user can see exactly what was done on their behalf.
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
					className={`size-3.5 transition-transform ${open ? "rotate-90" : ""}`}
				/>
			</button>
			<Input open={open} input={message.toolInput} />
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

// What the agent gave the tool, as indented JSON, shown as it is.
function Input({ open, input }: { open: boolean; input: Message["toolInput"] }) {
	if (!open) return null;
	return (
		<pre className="ms-5 overflow-x-auto rounded-sm bg-hairline-soft p-2 font-mono text-body-sm text-body">
			{JSON.stringify(input, null, 2)}
		</pre>
	);
}
