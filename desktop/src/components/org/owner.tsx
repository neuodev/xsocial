import { Menu, Skeleton } from "@xsocial/ui";

import { api, type Member, type Org, type Status } from "@/api";
import { Row } from "@/components/settings/card";
import { type Loaded, useCommand } from "@/hooks/command";
import { useSaved } from "@/hooks/optimistic/saved";

// The option that gives each new lead to whoever adds it, as no member is named.
const ADDER = "";

// The option showing the member named for new leads; none named is "Whoever adds them".
function optionOf(owner: string | null): string {
	if (owner === null) return ADDER;
	return owner;
}

// Who the org's new leads go to, whoever adds them (the Chrome extension's auto-add too): one
// member, or each to whoever adds it, a row of the Org group (org.tsx). An admin picks; a member
// sees it. Leads already on the list keep their owner; an admin gives them to another on the
// Leads screen.
//
//   │ New leads go to                               (Omar Ali ▾) │
//   │ Whoever adds a lead owns it, unless a member is named here.  │
export function DefaultOwner({
	org,
	status,
	onChanged,
}: {
	org: Org;
	status: Loaded<Status>;
	// Loads the status again, settling once it has: what a change holds out for.
	onChanged: () => Promise<void>;
}) {
	const [members] = useCommand(() => api.orgMembers(org.id), org.id);
	return (
		<Row
			label="New leads go to"
			help="Whoever adds a lead owns it, unless a member is named here. A lead's owner reviews its activity, and their Claude writes its proposals."
		>
			<Choice org={org} status={status} members={members} onChanged={onChanged} />
		</Row>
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
	onChanged: () => Promise<void>;
}) {
	if (status.state === "loading" || members.state === "loading") {
		return <Skeleton className="h-8 w-40" label="Loading who new leads go to" />;
	}
	if (status.state === "failed" || members.state === "failed") return null;
	return (
		<OwnerMenu
			saved={status.data.defaultOwnerId}
			members={members.data}
			admin={org.role === "admin"}
			reload={onChanged}
		/>
	);
}

// The menu, once the status and members are loaded: whoever adds them, or each member by name.
// Optimistic (hooks/optimistic/saved.ts): the one picked shows at once and holds until the status loads
// again; a refusal toasts and the reload puts back who was named.
function OwnerMenu({
	saved,
	members,
	admin,
	reload,
}: {
	saved: string | null;
	members: Member[];
	admin: boolean;
	reload: () => Promise<void>;
}) {
	const [shown, change] = useSaved({
		saved: optionOf(saved),
		save: (owner) => api.setDefaultOwner(owner === ADDER ? null : owner),
		reload,
	});
	const options = [
		{ value: ADDER, label: "Whoever adds them" },
		...members.map((member) => ({ value: member.userId, label: member.name })),
	];
	return (
		<Menu
			aria-label="New leads go to"
			value={shown}
			options={options}
			onChange={change}
			disabled={!admin}
		/>
	);
}
