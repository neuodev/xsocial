import { KINDS, type Kind, type Lead } from "@/api";
import { Pill } from "@/components/common/pill";
import { Select } from "@/components/common/select";
import { leadLabel } from "@/format";
import type { Loaded } from "@/hooks/command";

const KIND_LABELS: Record<Kind, string> = {
	post: "Posts",
	comment: "Comments",
};

// Which part of the feed shows: what is new to the user (the default), everything, or one kind.
export type View = "new" | "all" | Kind;

// Narrows the feed with category pills (New, All, Posts, Comments) and to some leads (a select).
export function Filters({
	view,
	onView,
	leadIds,
	onLeads,
	leads,
}: {
	view: View;
	onView: (view: View) => void;
	leadIds: string[];
	onLeads: (leadIds: string[]) => void;
	leads: Loaded<Lead[]>;
}) {
	return (
		<div className="flex flex-wrap items-center gap-2">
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
			<LeadSelect leadIds={leadIds} onLeads={onLeads} leads={leads} />
		</div>
	);
}

// Every lead, or some, picked from a list with a search box: nothing chosen means every lead.
function LeadSelect({
	leadIds,
	onLeads,
	leads,
}: {
	leadIds: string[];
	onLeads: (leadIds: string[]) => void;
	leads: Loaded<Lead[]>;
}) {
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
