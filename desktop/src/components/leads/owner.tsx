import type { LeadId, UserId } from "@xsocial/common";
import { Menu, Property } from "@xsocial/ui";

import { api, type Member, type Org } from "@/api";
import { memberOf, nameOf, ordered } from "@/components/issues/people";
import { MemberAvatar } from "@/components/org/avatar";
import type { Loaded } from "@/hooks/command";
import { useSaved } from "@/hooks/optimistic/saved";

/**
 * Who owns a lead: whose review its activities go to and whose desktop writes its proposals.
 * Their disc, their name on hover and for screen readers; nothing until the members load. For an
 * admin, the disc opens a menu of the org's members to give the lead to (`Reassign`); for anyone
 * else it only shows who.
 *
 *   (OA)   title "Owned by Omar Ali"
 */
export function Owner({
	leadId,
	ownerId,
	members,
	admin,
	reload,
}: {
	/** The lead it shows the owner of. */
	leadId: LeadId;
	/** The id of the member who owns it. */
	ownerId: UserId;
	/** The org's members, as loaded. */
	members: Loaded<Member[]>;
	/** Whether the user is one of the org's admins, who alone may give a lead to another member. */
	admin: boolean;
	/** Loads the leads again, settling once it has: what a new owner's disc holds out for. */
	reload: () => Promise<void>;
}) {
	if (members.state !== "ready") return null;
	if (admin)
		return <Reassign leadId={leadId} ownerId={ownerId} members={members.data} reload={reload} />;

	/** The owner's disc, for anyone else; nothing for an owner no longer in the org. */
	const owner = members.data.find((member) => member.userId === ownerId);
	if (owner === undefined) return null;
	const owned = `Owned by ${owner.name}`;
	return (
		<span title={owned} className="shrink-0">
			<MemberAvatar member={owner} size="sm" />
			<span className="sr-only">{owned}</span>
		</span>
	);
}

/**
 * The owner's disc as a menu of the org's members by name, the owner checked: picking another
 * gives them the lead. Optimistic (hooks/optimistic/saved.ts, `useSaved`): their disc shows at
 * once and holds until the leads load again; a refusal toasts, and the reload puts the owner back.
 *
 *   (OA) ← click
 *   ┌──────────────────────┐
 *   │ Give to…             │
 *   │ (JD) Jane Doe        │
 *   │ (OA) Omar Ali     ✓  │
 *   └──────────────────────┘
 */
function Reassign({
	leadId,
	ownerId,
	members,
	reload,
}: {
	/** The lead it gives. */
	leadId: LeadId;
	/** The id of the member who owns it, as loaded. */
	ownerId: UserId;
	/** The org's members, to give it to. */
	members: Member[];
	/** Loads the leads again, settling once it has. */
	reload: () => Promise<void>;
}) {
	const [shown, give] = useSaved({
		saved: ownerId,
		save: (owner) => api.assignLeads({ ids: [leadId], owner }),
		reload,
	});
	const owner = memberOf(members, shown);

	/** The member picked by their menu value, by their id; none for one no longer listed. */
	function pick(value: string) {
		const member = members.find((each) => each.userId === value);
		if (member !== undefined) give(member.userId);
	}

	/** Each member by name, with their disc. */
	const choices = ordered(members, null).map((member) => ({
		value: member.userId,
		label: member.name,
		icon: <MemberAvatar member={member} size="xs" />,
	}));
	return (
		<span className="shrink-0">
			<Property
				aria-label={`Owned by ${nameOf(owner)}: give to…`}
				placeholder="Give to…"
				look="bare"
				choices={choices}
				value={shown}
				onChange={pick}
				trigger={<MemberAvatar member={owner} size="sm" />}
			/>
		</span>
	);
}

/**
 * For an admin, once leads are picked: a menu of the org's members to give them all to.
 *
 *   (Assign to… ▾)
 *   ┌──────────────────┐
 *   │ Jane Doe         │
 *   │ Omar Ali         │
 *   └──────────────────┘
 */
export function AssignTo({
	org,
	members,
	picked,
	onAssign,
}: {
	/** The org the user is in, whose role says whether they are an admin; null for none. */
	org: Org | null;
	/** The org's members, as loaded. */
	members: Loaded<Member[]>;
	/** How many leads are picked. */
	picked: number;
	/** Gives the picked leads to the member of this id. */
	onAssign: (owner: UserId) => void;
}) {
	if (org === null || org.role !== "admin") return null;
	if (picked === 0 || members.state !== "ready") return null;
	const listed = members.data;
	const options = listed.map((member) => ({ value: member.userId, label: member.name }));

	/** The member picked by their menu value, by their id; none for one no longer listed. */
	function assign(value: string) {
		const member = listed.find((each) => each.userId === value);
		if (member !== undefined) onAssign(member.userId);
	}

	return (
		<Menu
			aria-label="Assign the picked leads to"
			placeholder="Assign to…"
			value=""
			options={options}
			onChange={assign}
		/>
	);
}
