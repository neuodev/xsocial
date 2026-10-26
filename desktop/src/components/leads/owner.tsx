import { Menu } from "@xsocial/ui";

import type { Member, Org } from "@/api";
import { MemberAvatar } from "@/components/org/avatar";
import type { Loaded } from "@/hooks/command";

// Who owns a lead: whose review its activities go to and whose desktop writes its proposals. An
// avatar of their initials, their email on hover and for screen readers; nothing until the
// members load, or for an owner no longer in the org.
//
//   (OM)   title "Owned by omar@acme.com"
export function Owner({ ownerId, members }: { ownerId: string; members: Loaded<Member[]> }) {
	if (members.state !== "ready") return null;
	const owner = members.data.find((member) => member.userId === ownerId);
	if (owner === undefined) return null;
	const owned = `Owned by ${owner.email}`;
	return (
		<span title={owned} className="shrink-0">
			<MemberAvatar member={owner} size="sm" />
			<span className="sr-only">{owned}</span>
		</span>
	);
}

// For an admin, once leads are picked: a menu of the org's members to give them all to.
//
//   (Assign to… ▾)
//   ┌──────────────────┐
//   │ jane@acme.com    │
//   │ omar@acme.com    │
//   └──────────────────┘
export function AssignTo({
	org,
	members,
	picked,
	onAssign,
}: {
	org: Org | null;
	members: Loaded<Member[]>;
	picked: number;
	onAssign: (owner: string) => void;
}) {
	if (org === null || org.role !== "admin") return null;
	if (picked === 0 || members.state !== "ready") return null;
	const options = members.data.map((member) => ({ value: member.userId, label: member.email }));
	return (
		<Menu
			aria-label="Assign the picked leads to"
			placeholder="Assign to…"
			value=""
			options={options}
			onChange={onAssign}
		/>
	);
}
