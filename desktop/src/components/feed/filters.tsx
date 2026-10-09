import { KINDS, type Kind, type Lead } from "@/api";
import { Select } from "@/components/common/select";
import { leadLabel } from "@/format";
import type { Loaded } from "@/hooks/command";

const KIND_LABELS: Record<Kind, string> = {
	post: "Posts",
	comment: "Comments",
	reaction: "Reactions",
};

// Narrows the feed to one kind of activity (category pills) and one lead (a select).
export function Filters({
	kind,
	onKind,
	leadId,
	onLead,
	leads,
}: {
	kind: Kind | null;
	onKind: (kind: Kind | null) => void;
	leadId: string | null;
	onLead: (leadId: string | null) => void;
	leads: Loaded<Lead[]>;
}) {
	return (
		<div className="flex flex-wrap items-center gap-2">
			<Pill label="All" active={kind === null} onClick={() => onKind(null)} />
			{KINDS.map((item) => (
				<Pill
					key={item}
					label={KIND_LABELS[item]}
					active={kind === item}
					onClick={() => onKind(item)}
				/>
			))}
			<LeadSelect leadId={leadId} onLead={onLead} leads={leads} />
		</div>
	);
}

function Pill({ label, active, onClick }: { label: string; active: boolean; onClick: () => void }) {
	const colors = active
		? "border-primary bg-primary text-on-primary hover:bg-primary/85"
		: "border-hairline bg-canvas-elevated text-ink hover:bg-hairline-soft";
	return (
		<button
			type="button"
			aria-pressed={active}
			className={`h-8 rounded-full border px-4 text-button-md transition-colors ${colors}`}
			onClick={onClick}
		>
			{label}
		</button>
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
