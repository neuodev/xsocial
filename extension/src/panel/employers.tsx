import {
	type Company,
	type CompanyId,
	CompanyIdSchema,
	companiesOffered,
	companyName,
	type LeadId,
	safe,
} from "@xsocial/common";
import { Avatar, type Choice, PropertySet, toast } from "@xsocial/ui";
import { Building } from "lucide-react";
import { startTransition, useCallback, useEffect, useOptimistic, useState } from "react";
import { difference } from "remeda";

import type { Lead } from "@/desktop";
import { desktop } from "@/panel/connection";

/**
 * The companies a lead works at, under their card beside their profile (profile.tsx), picked
 * from Linear's menu (@xsocial/ui's `PropertySet`), as the window's lead profile does
 * (desktop/src/components/companies/employers.tsx): the companies followed latest, a page of
 * them, and the lead's own beside them.
 *
 *   Companies
 *   (🏢 Neuodev, Acme)   ← opens the menu: ✓ Neuodev, ✓ Acme, Globex …
 *
 * Every pick is optimistic: it shows at once, each link or unlink is sent, and it holds until
 * the lead's companies are read again; a refusal toasts, and the read puts back what is true.
 */
export function Employers({ lead }: { lead: Lead }) {
	const [own, setOwn] = useState<Company[]>([]);
	const [latest, setLatest] = useState<Company[]>([]);
	const [shown, setShown] = useOptimistic<CompanyId[]>(own.map((company) => company.id));

	/** The lead's companies, read again after each pick. */
	const read = useCallback(async () => {
		const answer = await safe(desktop().leadCompanies(lead.id));
		if (answer.errored()) return toast(answer.error().message);
		setOwn(answer.unwrap());
	}, [lead.id]);

	/** The companies followed, read once, beside the lead's own. */
	const readFollowed = useCallback(async () => {
		const answer = await safe(desktop().companies());
		if (answer.errored()) return toast(answer.error().message);
		setLatest(answer.unwrap());
	}, []);

	useEffect(() => {
		void read();
		void readFollowed();
	}, [read, readFollowed]);

	/**
	 * Links the lead to each company newly picked and unlinks them from each left, then reads.
	 *
	 *   linked [a, b], picked [b, c] → link to c, unlink from a
	 */
	function pick(picked: string[]) {
		const next = picked.map((id) => CompanyIdSchema.parse(id));
		const before = own.map((company) => company.id);
		startTransition(async () => {
			setShown(next);
			const answer = await safe(relinked({ leadId: lead.id, before, next }));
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
	const links = difference(next, before).map((id) => desktop().linkLeads(id, [leadId]));
	const unlinks = difference(before, next).map((id) => desktop().unlinkLeads(id, [leadId]));
	await Promise.all([...links, ...unlinks]);
}

/** The chip: the companies' names, or "Link to a company" in grey while there is none. */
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
