import { Button, IconButton, Menu, Skeleton } from "@xsocial/ui";
import { UserMinus } from "lucide-react";
import { startTransition, useOptimistic } from "react";

import { api, type Member, ORG_ROLES, type Org, type OrgRole, toastFailure } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { MemberAvatar } from "@/components/org/avatar";
import { Block, Group } from "@/components/settings/card";
import { date } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { useSaved } from "@/hooks/optimistic/saved";

/** Each role's name, as the org's screens show it. */
export const ROLE_LABELS: Record<OrgRole, string> = { admin: "Admin", member: "Member" };

/** The roles as a menu's options, in the order `ORG_ROLES` lists them: Admin, Member. */
export const ROLE_OPTIONS = ORG_ROLES.map((role) => ({ value: role, label: ROLE_LABELS[role] }));

/**
 * The role a menu's value names; null for anything else, which a menu of `ROLE_OPTIONS` never
 * gives.
 *
 *   "admin" → admin; "owner" → null
 */
export function roleOf(value: string): OrgRole | null {
	const role = ORG_ROLES.find((each) => each === value);
	if (role === undefined) return null;
	return role;
}

/**
 * The org's members, a group of their own, each with their role. An admin can change anyone's
 * role and remove anyone but themselves; anyone can leave. The server refuses whatever would
 * leave the org without an admin, with a toast saying so. Every change is optimistic: it shows at
 * once and holds until the members load again (`reload`), which undoes a refused one.
 *
 *   Members
 *   ┌──────────────────────────────────────────────────────────┐
 *   │ (JD) Jane Doe  You                   (Admin ▾)  (Leave)  │
 *   │      jane@acme.com · Joined Oct 10, 2026, 8:00 AM        │
 *   │ (OA) Omar Ali                        (Member ▾)   ⊖      │
 *   │      omar@acme.com · Joined Oct 12, 2026, 9:30 AM        │
 *   └──────────────────────────────────────────────────────────┘
 */
export function Members({ org, userId }: { org: Org; userId: string }) {
	const [members, reload] = useCommand(() => api.orgMembers(org.id), org.id, {
		topics: ["members"],
	});
	return (
		<Group title="Members" help="Who works in the org, and what each may do.">
			<Block>
				<MemberList members={members} org={org} userId={userId} reload={reload} />
			</Block>
		</Group>
	);
}

/** What the list is given beside its members. */
type Listing = {
	/** The org, whose role says what the user may change. */
	org: Org;
	/** The user's own id, whose row says "You" and offers to leave. */
	userId: string;
	/** Loads the members again, settling once it has: what each change holds out for. */
	reload: () => Promise<void>;
};

/** The members once they load, their shape while they do. */
function MemberList({ members, ...listing }: { members: Loaded<Member[]> } & Listing) {
	if (members.state === "loading")
		return <Skeleton className="h-16 w-full" label="Loading the members" />;
	if (members.state === "failed") return <Unavailable what="the members" />;
	return <Listed members={members.data} {...listing} />;
}

/**
 * The members loaded, less those being removed: one removed (or leaving) goes at once, and comes
 * back if the server refuses, as the members load again.
 */
function Listed({ members, org, userId, reload }: { members: Member[] } & Listing) {
	const [gone, hide] = useOptimistic<ReadonlySet<string>, string>(
		new Set(),
		(was, id) => new Set([...was, id]),
	);

	/** Hides the member `user` at once, removes them, then holds until the members load again. */
	function remove(user: string) {
		startTransition(async () => {
			hide(user);
			await toastFailure(api.removeMember({ org: org.id, user }));
			await reload();
		});
	}

	const shown = members.filter((member) => !gone.has(member.userId));
	return (
		<ul className="flex flex-col gap-3">
			{shown.map((member) => (
				<MemberItem
					key={member.userId}
					member={member}
					org={org}
					you={member.userId === userId}
					reload={reload}
					onRemove={() => remove(member.userId)}
				/>
			))}
		</ul>
	);
}

/**
 * One member: their disc and name, their email and when they joined under it, their role, and
 * leaving or removing them.
 *
 *   (JD) Jane Doe  You                                   (Admin ▾)  (Leave)
 *        jane@acme.com · Joined 3 Oct 2026
 */
function MemberItem({
	member,
	org,
	you,
	reload,
	onRemove,
}: {
	/** The member it shows. */
	member: Member;
	/** The org, whose role says what the user may change. */
	org: Org;
	/** Whether the member is the user. */
	you: boolean;
	/** Loads the members again, settling once it has. */
	reload: () => Promise<void>;
	/** Removes the member, or the user leaving. */
	onRemove: () => void;
}) {
	return (
		<li className="flex items-center gap-3">
			<MemberAvatar member={member} size="sm" />
			<div className="min-w-0 flex-1">
				<p className="flex items-center gap-2 text-body-md text-ink">
					<span className="truncate">{member.name}</span>
					<You you={you} />
				</p>
				<p className="truncate text-body-sm text-mute">
					{member.email} · Joined {date(member.createdAt)}
				</p>
			</div>
			<RoleOf member={member} org={org} reload={reload} />
			<Remove member={member} org={org} you={you} onRemove={onRemove} />
		</li>
	);
}

/** "You", beside the user's own name; nothing beside anyone else's. */
function You({ you }: { you: boolean }) {
	if (!you) return null;
	return (
		<span className="shrink-0 rounded-full bg-hairline-soft px-2 text-eyebrow text-body">You</span>
	);
}

/** The member's role: a menu to change it for an admin, its name for anyone else. */
function RoleOf({
	member,
	org,
	reload,
}: {
	/** The member whose role it shows. */
	member: Member;
	/** The org, whose role says whether the user may change it. */
	org: Org;
	/** Loads the members again, settling once it has. */
	reload: () => Promise<void>;
}) {
	if (org.role !== "admin")
		return <span className="text-body-sm text-body">{ROLE_LABELS[member.role]}</span>;
	return <RoleMenu member={member} org={org} reload={reload} />;
}

/**
 * An admin's menu of a member's role. Optimistic (hooks/optimistic/saved.ts): the role picked
 * shows at once and holds until the members load again; refused (the org's last admin), it goes
 * back.
 */
function RoleMenu({
	member,
	org,
	reload,
}: {
	/** The member whose role it changes. */
	member: Member;
	/** The org they are in. */
	org: Org;
	/** Loads the members again, settling once it has. */
	reload: () => Promise<void>;
}) {
	const [role, change] = useSaved<OrgRole>({
		saved: member.role,
		save: (picked) => api.setMemberRole({ org: org.id, user: member.userId, role: picked }),
		reload,
	});

	/** Changes the role to the menu's value; anything it can't say as a role is left alone. */
	function pick(value: string) {
		const picked = roleOf(value);
		if (picked === null) return;
		change(picked);
	}

	return (
		<Menu
			aria-label={`Role of ${member.name}`}
			value={role}
			options={ROLE_OPTIONS}
			onChange={pick}
		/>
	);
}

/** Leave for the user's own row; for an admin, removing anyone else; nothing otherwise. */
function Remove({
	member,
	org,
	you,
	onRemove,
}: {
	/** The member of the row. */
	member: Member;
	/** The org, whose role says whether the user may remove others. */
	org: Org;
	/** Whether the member is the user. */
	you: boolean;
	/** Removes the member, or the user leaving. */
	onRemove: () => void;
}) {
	if (you) return <Leave onLeave={onRemove} />;
	if (org.role !== "admin") return null;
	return (
		<IconButton
			label={`Remove ${member.name}`}
			hint="They lose access to the org until invited again."
			icon={<UserMinus aria-hidden="true" />}
			onClick={onRemove}
		/>
	);
}

/** The user leaving the org, on their own row. */
function Leave({ onLeave }: { onLeave: () => void }) {
	return (
		<Button variant="ghost" onClick={onLeave}>
			Leave
		</Button>
	);
}
