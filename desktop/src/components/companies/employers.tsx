import {
	type Company,
	type CompanyId,
	CompanyIdSchema,
	companiesOffered,
	companyName,
	type LeadId,
} from "@xsocial/common";
import { Avatar, type Choice, PropertySet } from "@xsocial/ui";
import { Building } from "lucide-react";
import { startTransition, useOptimistic } from "react";
import { difference } from "remeda";

import { api, toastFailure } from "@/api";
import { useCommand } from "@/hooks/command";

/**
 * The companies a lead works at, on their profile (profile/profile.tsx): each with its logo and
 * name, and Linear's menu (@xsocial/ui's `PropertySet`) to link them to more of the companies
 * followed, or unlink them, as the company page links its leads from its side (leads.tsx).
 *
 *   Companies   🏢 Neuodev, Acme
 *   ┌──────────────────────────────┐
 *   │ Link to a company…           │
 *   │ (N) Neuodev               ✓  │
 *   │ (A) Acme                  ✓  │
 *   │ (G) Globex                   │
 *   └──────────────────────────────┘
 *
 * The menu lists the companies followed latest, a page of them (50), and the lead's own beside
 * them; typing narrows them. Every pick is optimistic: it shows at once, each link or unlink is
 * sent, and it holds until the lead's companies load again; a refusal toasts, and the reload puts
 * back what is true.
 */
export function Employers({ leadId }: { leadId: LeadId }) {
	const [linked, reload] = useCommand(() => api.leadCompanies(leadId), leadId);
	const [followed] = useCommand(() => api.companies({}, null), "followed");
	const own = linked.state === "ready" ? linked.data : [];
	const latest = followed.state === "ready" ? followed.data.items : [];
	const [shown, setShown] = useOptimistic<CompanyId[]>(own.map((company) => company.id));

	/**
	 * Links the lead to each company newly picked and unlinks them from each left, then reloads.
	 *
	 *   linked [a, b], picked [b, c] → link to c, unlink from a
	 */
	function pick(picked: string[]) {
		const next = picked.map((id) => CompanyIdSchema.parse(id));
		const before = own.map((company) => company.id);
		startTransition(async () => {
			setShown(next);
			await toastFailure(relinked({ leadId, before, next }));
			await reload();
		});
	}

	const companies = companiesOffered(own, latest);
	const choices: Choice[] = companies.map((company) => ({
		value: company.id,
		label: companyName(company),
		icon: <Avatar label={companyName(company)} url={company.logoUrl} size="xs" />,
	}));
	return (
		<PropertySet
			aria-label="Companies"
			placeholder="Link to a company…"
			look="row"
			choices={choices}
			values={shown}
			onChange={pick}
			trigger={<Named has={companies.filter((company) => shown.includes(company.id))} />}
		/>
	);
}

/**
 * The links and unlinks that take the lead from the companies `before` to those `next`, sent
 * together.
 *
 *   before [a, b], next [b, c] → link to c, unlink from a
 */
async function relinked({
	leadId,
	before,
	next,
}: {
	leadId: LeadId;
	before: CompanyId[];
	next: CompanyId[];
}): Promise<void> {
	const links = difference(next, before).map((id) => api.linkLeads({ id, leads: [leadId] }));
	const unlinks = difference(before, next).map((id) => api.unlinkLeads({ id, leads: [leadId] }));
	await Promise.all([...links, ...unlinks]);
}

/** The trigger: the companies' names, or "Link to a company" in grey while there is none. */
function Named({ has }: { has: Company[] }) {
	const icon = <Building className="size-3.5 shrink-0 text-body" aria-hidden="true" />;
	if (has.length === 0) {
		return (
			<>
				{icon}
				<span className="text-mute">Link to a company</span>
			</>
		);
	}
	return (
		<>
			{icon}
			<span className="truncate">{has.map(companyName).join(", ")}</span>
		</>
	);
}
