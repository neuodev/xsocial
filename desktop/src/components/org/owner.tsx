import { Menu, Skeleton } from "@xsocial/ui";

import { api, attempt, type Member, type Org, type Status } from "@/api";
import { type Loaded, useCommand } from "@/hooks/command";

// The option that gives each new lead to whoever adds it, as no member is named.
const ADDER = "";

// The option showing the member named for new leads; none named is "Whoever adds them".
function optionOf(owner: string | null): string {
	if (owner === null) return ADDER;
	return owner;
}

// Who the org's new leads go to, whoever adds them (the Chrome extension's auto-add too): one
// member, or each to whoever adds it. An admin picks; a member sees it. Leads already on the list
// keep their owner; an admin gives them to another on the Leads screen.
//
//   New leads go to                                     (omar@acme.com ▾)
//   Whoever adds a lead owns it, unless a member is named here.
export function DefaultOwner({
	org,
	status,
	onChanged,
}: {
	org: Org;
	status: Loaded<Status>;
	onChanged: () => void;
}) {
	const [members] = useCommand(() => api.orgMembers(org.id), org.id);
	return (
		<div className="flex flex-col gap-2 border-hairline-soft border-t pt-3">
			<div className="flex items-center justify-between gap-3">
				<p className="text-label-sm text-ink">New leads go to</p>
				<Choice org={org} status={status} members={members} onChanged={onChanged} />
			</div>
			<p className="text-body-sm text-mute">
				Whoever adds a lead owns it, unless a member is named here. A lead's owner reviews its
				activity, and their Claude writes its proposals.
			</p>
		</div>
	);
}

function Choice({
	org,
	status,
	members,
	onChanged,
}: {
	org: Org;
	status: Loaded<Status>;
	members: Loaded<Member[]>;
	onChanged: () => void;
}) {
	if (status.state === "loading" || members.state === "loading") {
		return <Skeleton className="h-8 w-40" label="Loading who new leads go to" />;
	}
	if (status.state === "failed" || members.state === "failed") return null;

	async function change(owner: string) {
		await attempt(() => api.setDefaultOwner(owner === ADDER ? null : owner));
		onChanged();
	}

	const options = [
		{ value: ADDER, label: "Whoever adds them" },
		...members.data.map((member) => ({ value: member.userId, label: member.email })),
	];
	return (
		<Menu
			aria-label="New leads go to"
			value={optionOf(status.data.defaultOwnerId)}
			options={options}
			onChange={change}
			disabled={org.role !== "admin"}
		/>
	);
}
