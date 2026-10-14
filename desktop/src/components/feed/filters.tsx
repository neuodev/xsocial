import { Pill, Select } from "@xsocial/ui";

import { KINDS, type Kind, type Lead, type Status } from "@/api";
import { leadLabel } from "@/format";
import type { Loaded } from "@/hooks/command";

const KIND_LABELS: Record<Kind, string> = {
	post: "Posts",
	comment: "Comments",
};

// Which part of the Activity screen shows: what waits for the user's review (the default), what
// Xsocial is writing its suggestion for, or the feed: what is new to the user, everything, or one
// kind.
export type View = "review" | "writing" | "new" | "all" | Kind;

// Whether a view is the feed, which a lead can narrow; To review and Writing list everything.
function isFeed(view: View): boolean {
	return view !== "review" && view !== "writing";
}

// Picks the view with pills (To review, Writing, New, All, Posts, Comments), To review and
// Writing with how many they hold, and narrows the feed to some leads (a select).
export function Filters({
	view,
	onView,
	leadIds,
	onLeads,
	leads,
	status,
}: {
	view: View;
	onView: (view: View) => void;
	leadIds: string[];
	onLeads: (leadIds: string[]) => void;
	leads: Loaded<Lead[]>;
	status: Loaded<Status>;
}) {
	const counts = countsOf(status);
	return (
		<div className="flex flex-wrap items-center gap-2">
			<Pill
				label="To review"
				active={view === "review"}
				count={counts?.review}
				onClick={() => onView("review")}
			/>
			<Pill
				label="Writing"
				active={view === "writing"}
				count={counts?.writing}
				onClick={() => onView("writing")}
			/>
			<Pill label="New" active={view === "new"} onClick={() => onView("new")} />
			<Pill label="All" active={view === "all"} onClick={() => onView("all")} />
			{KINDS.map((item) => (
				<Pill
					key={item}
					label={KIND_LABELS[item]}
					active={view === item}
					onClick={() => onView(item)}
				/>
			))}
			<LeadSelect view={view} leadIds={leadIds} onLeads={onLeads} leads={leads} />
		</div>
	);
}

// How many activities wait for review, and how many suggestions are being written or failed to
// be; none while the app's status loads.
//
//   { toReview: 4, writing: 1, failedWriting: 2 } → { review: 4, writing: 3 }
function countsOf(status: Loaded<Status>): { review: number; writing: number } | null {
	if (status.state !== "ready") return null;
	const { toReview, writing, failedWriting } = status.data;
	return { review: toReview, writing: writing + failedWriting };
}

// Every lead, or some, picked from a list with a search box: nothing chosen means every lead.
// Only for the feed's views.
function LeadSelect({
	view,
	leadIds,
	onLeads,
	leads,
}: {
	view: View;
	leadIds: string[];
	onLeads: (leadIds: string[]) => void;
	leads: Loaded<Lead[]>;
}) {
	if (!isFeed(view)) return null;
	if (leads.state !== "ready" || leads.data.length === 0) return null;
	const options = leads.data.map((lead) => ({ value: lead.id, label: leadLabel(lead) }));
	return (
		<Select
			aria-label="Leads"
			className="ms-auto w-56"
			values={leadIds}
			options={options}
			onChange={onLeads}
			placeholder="Every lead"
			clearable
		/>
	);
}
