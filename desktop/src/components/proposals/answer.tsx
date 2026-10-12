import { Skeleton } from "@xsocial/ui";
import { ChevronDown, Sparkles } from "lucide-react";
import { useState } from "react";

import { type Activity, api, type ProposalStatus } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Outcome } from "@/components/proposals/proposal";
import { Transcript } from "@/components/proposals/transcript";
import { useCommand } from "@/hooks/command";

// What Xsocial suggests for each kind of activity: for a post, how to engage with it (a reaction,
// then a repost, a comment to choose from, or nothing more); for a comment, replies. The window never
// names the model behind it: to the user, it is all Xsocial.
const TITLES: Record<Activity["kind"], string> = {
	post: "Suggested engagement",
	comment: "Suggested replies",
};

// Where the proposal stands, as its fold's line says it. Only "To review" asks for the user,
// so only it takes the accent blue.
const STATUS_LABELS: Record<ProposalStatus, string> = {
	writing: "Writing…",
	proposed: "To review",
	queued: "Approved, queued",
	published: "Published",
	failed: "Failed",
	declined: "Declined",
};

// The proposal answering an activity, folded under its card in the feed: one line saying where
// it stands ("Claude's replies · To review") that opens to the same review as on the Proposals
// screen. Nothing for an activity without one. Closed until clicked, and the proposal is only
// read then, so the feed loads as fast as before.
export function Answer({ activity }: { activity: Activity }) {
	const [open, setOpen] = useState(false);
	if (activity.proposalStatus === null) return null;
	const status = activity.proposalStatus;
	const tone = status === "proposed" ? "text-link" : "text-mute";
	const toggle = () => setOpen(!open);
	// One line: the fold's title and status (a toggle), the transcript's button (with the
	// advanced setting on), and the chevron, a second toggle out of the tab order and hidden from
	// screen readers, which hear the first. Not one button for all: a button cannot hold another.
	return (
		<div className="mt-4 border-hairline border-t pt-3">
			<div className="flex items-center gap-2">
				<button
					type="button"
					aria-expanded={open}
					className="flex flex-1 cursor-pointer items-center gap-2 rounded-sm py-1 text-body-sm hover:text-ink"
					onClick={toggle}
				>
					<Sparkles aria-hidden="true" className="size-4 text-mute" />
					<span className="text-label-sm text-ink">{TITLES[activity.kind]}</span>
					<span className={tone}>· {STATUS_LABELS[status]}</span>
				</button>
				<ProposalTranscript proposalId={activity.proposalId} />
				<Chevron open={open} onClick={toggle} />
			</div>
			<Opened open={open} activity={activity} />
		</div>
	);
}

function ProposalTranscript({ proposalId }: { proposalId: string | null }) {
	if (proposalId === null) return null;
	return <Transcript proposalId={proposalId} />;
}

function Chevron({ open, onClick }: { open: boolean; onClick: () => void }) {
	const turn = open ? "rotate-180" : "";
	return (
		<button
			type="button"
			aria-hidden="true"
			tabIndex={-1}
			className="flex size-8 cursor-pointer items-center justify-center rounded-full text-mute hover:bg-hairline-soft hover:text-ink"
			onClick={onClick}
		>
			<ChevronDown className={`size-4 transition-transform ${turn}`} />
		</button>
	);
}

function Opened({ open, activity }: { open: boolean; activity: Activity }) {
	if (!open) return null;
	return <Loaded activity={activity} />;
}

// Mounted only while open, so the proposal is read then, and again whenever the app says
// something changed (an approval here, Claude finishing it).
function Loaded({ activity }: { activity: Activity }) {
	const [proposal] = useCommand(() => api.activityProposal(activity.id), activity.id);
	if (proposal.state === "loading") {
		return <Skeleton className="mt-3 h-32 w-full" label="Loading the suggestions" />;
	}
	if (proposal.state === "failed") return <Unavailable what="the suggestions" />;
	if (proposal.data === null) return null;
	return (
		<div className="mt-3">
			<Outcome proposal={proposal.data} activity={activity} />
		</div>
	);
}
