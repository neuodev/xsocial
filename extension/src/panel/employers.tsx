import { type Company, companiesOffered, companyName, safeAsync } from "@xsocial/common";
import { Avatar, type Choice, PropertySet, toast } from "@xsocial/ui";
import { Building } from "lucide-react";
import { startTransition, useCallback, useEffect, useOptimistic, useState } from "react";

import type { Lead } from "@/desktop";
import { desktop } from "@/panel/connection";

// The companies a lead works at, under their card beside their profile (profile.tsx), picked
// from Linear's menu (@xsocial/ui's `PropertySet`), as the window's lead profile does
// (desktop/src/components/companies/employers.tsx): the companies followed latest, a page of
// them, and the lead's own beside them.
//
//   Companies
//   (🏢 Neuodev, Acme)   ← opens the menu: ✓ Neuodev, ✓ Acme, Globex …
//
// Every pick is optimistic: it shows at once, each link or unlink is sent, and it holds until
// the lead's companies are read again; a refusal toasts, and the read puts back what is true.
export function Employers({ lead }: { lead: Lead }) {
	const [own, setOwn] = useState<Company[]>([]);
	const [latest, setLatest] = useState<Company[]>([]);
	const [shown, setShown] = useOptimistic(own.map((company) => company.id));

	// The lead's companies, read again after each pick; the companies followed, once.
	const read = useCallback(async () => {
		const answer = await safeAsync(() => desktop().leadCompanies(lead.id));
		if (answer.errored()) return toast(answer.error().message);
		setOwn(answer.unwrap());
	}, [lead.id]);
	useEffect(() => {
		void read();
		void safeAsync(() => desktop().companies()).then((answer) => {
			if (answer.errored()) return toast(answer.error().message);
			setLatest(answer.unwrap());
		});
	}, [read]);

	// Links the lead to each company newly picked and unlinks them from each left, then reads.
	//
	//   linked [a, b], picked [b, c] → link to c, unlink from a
	function pick(next: string[]) {
		const before = own.map((company) => company.id);
		startTransition(async () => {
			setShown(next);
			const answer = await safeAsync(() => relinked({ leadId: lead.id, before, next }));
			if (answer.errored()) toast(answer.error().message);
			await read();
		});
	}

	const companies = companiesOffered(own, latest);
	const choices: Choice[] = companies.map((company) => ({
		value: company.id,
		label: companyName(company),
		icon: <Avatar label={companyName(company)} url={company.logoUrl} size="xs" />,
	}));
	return (
		<section aria-label="Their companies" className="flex flex-col gap-1">
			<h2 className="text-label-sm text-ink">Companies</h2>
			<PropertySet
				aria-label="Companies"
				placeholder="Link to a company…"
				look="chip"
				choices={choices}
				values={shown}
				onChange={pick}
				trigger={<Named has={companies.filter((company) => shown.includes(company.id))} />}
			/>
		</section>
	);
}

// The links and unlinks that take the lead from `before` to `next`, one after the other.
async function relinked({
	leadId,
	before,
	next,
}: {
	leadId: string;
	before: string[];
	next: string[];
}): Promise<void> {
	for (const id of next.filter((each) => !before.includes(each))) {
		await desktop().linkLeads(id, [leadId]);
	}
	for (const id of before.filter((each) => !next.includes(each))) {
		await desktop().unlinkLeads(id, [leadId]);
	}
}

// The chip: the companies' names, or "Link to a company" in grey while there is none.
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
