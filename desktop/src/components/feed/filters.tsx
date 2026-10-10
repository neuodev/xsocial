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

// Narrows the feed with category pills (New, All, Posts, Comments) and to one lead (a select).
export function Filters({
	view,
	onView,
	leadId,
	onLead,
	leads,
}: {
	view: View;
	onView: (view: View) => void;
	leadId: string | null;
	onLead: (leadId: string | null) => void;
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
			<LeadSelect leadId={leadId} onLead={onLead} leads={leads} />
		</div>
	);
}

// Every lead, or one, picked from a list with a search box: nothing chosen means every lead.
function LeadSelect({
	leadId,
	onLead,
	leads,
}: {
	leadId: string | null;
	onLead: (leadId: string | null) => void;
	leads: Loaded<Lead[]>;
}) {
	if (leads.state !== "ready" || leads.data.length === 0) return null;
	const options = leads.data.map((lead) => ({ value: lead.id, label: leadLabel(lead) }));
	return (
		<Select
			aria-label="Lead"
			className="ms-auto w-56"
			value={leadId}
			options={options}
			onChange={onLead}
			placeholder="Every lead"
			clearable
		/>
	);
}
