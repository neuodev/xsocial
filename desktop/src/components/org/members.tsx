import { Button, IconButton, Menu, Skeleton } from "@xsocial/ui";
import { UserMinus } from "lucide-react";

import { api, attempt, type Member, ORG_ROLES, type Org, type OrgRole } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { MemberAvatar } from "@/components/org/avatar";
import { Block, Group } from "@/components/settings/card";
import { date } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

export const ROLE_LABELS: Record<OrgRole, string> = { admin: "Admin", member: "Member" };

export const ROLE_OPTIONS = ORG_ROLES.map((role) => ({ value: role, label: ROLE_LABELS[role] }));

// The org's members, a group of their own, each with their role. An admin can change anyone's
// role and remove anyone but themselves; anyone can leave. The server refuses whatever would
// leave the org without an admin, with a toast saying so.
//
//   Members
//   ┌──────────────────────────────────────────────────────────┐
//   │ (JA) jane@acme.com  You              (Admin ▾)  (Leave)  │
//   │      Joined Oct 10, 2026, 8:00 AM                        │
//   │ (OM) omar@acme.com                   (Member ▾)   ⊖      │
//   │      Joined Oct 12, 2026, 9:30 AM                        │
//   └──────────────────────────────────────────────────────────┘
export function Members({ org, userId }: { org: Org; userId: string }) {
	const [members] = useCommand(() => api.orgMembers(org.id), org.id);
	return (
		<Group title="Members" help="Who works in the org, and what each may do.">
			<Block>
				<MemberList members={members} org={org} userId={userId} />
			</Block>
		</Group>
	);
}

function MemberList({
	members,
	org,
	userId,
}: {
	members: Loaded<Member[]>;
	org: Org;
	userId: string;
}) {
	if (members.state === "loading") {
		return <Skeleton className="h-16 w-full" label="Loading the members" />;
	}
	if (members.state === "failed") return <Unavailable what="the members" />;
	return (
		<ul className="flex flex-col gap-3">
			{members.data.map((member) => (
				<MemberItem key={member.userId} member={member} org={org} you={member.userId === userId} />
			))}
		</ul>
	);
}

// One member: their disc and name, their email and when they joined under it, their role, and
// leaving or removing them.
//
//   (JD) Jane Doe  You                                   (Admin ▾)  (Leave)
//        jane@acme.com · Joined 3 Oct 2026
function MemberItem({ member, org, you }: { member: Member; org: Org; you: boolean }) {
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
			<RoleOf member={member} org={org} />
			<Remove member={member} org={org} you={you} />
		</li>
	);
}

function You({ you }: { you: boolean }) {
	if (!you) return null;
	return (
		<span className="shrink-0 rounded-full bg-hairline-soft px-2 text-eyebrow text-body">You</span>
	);
}

// The member's role: a menu to change it for an admin, its name for anyone else.
function RoleOf({ member, org }: { member: Member; org: Org }) {
	if (org.role !== "admin") {
		return <span className="text-body-sm text-body">{ROLE_LABELS[member.role]}</span>;
	}
	function change(value: string) {
		const role = ORG_ROLES.find((each) => each === value);
		if (role === undefined) return;
		attempt(() => api.setMemberRole({ org: org.id, user: member.userId, role }));
	}
	return (
		<Menu
			aria-label={`Role of ${member.name}`}
			value={member.role}
			options={ROLE_OPTIONS}
			onChange={change}
		/>
	);
}

// Leave for the user's own row; for an admin, removing anyone else; nothing otherwise.
function Remove({ member, org, you }: { member: Member; org: Org; you: boolean }) {
	const remove = () => attempt(() => api.removeMember({ org: org.id, user: member.userId }));
	if (you) {
		return (
			<Button variant="ghost" onClick={remove}>
				Leave
			</Button>
		);
	}
	if (org.role !== "admin") return null;
	return (
		<IconButton
			label={`Remove ${member.name}`}
			hint="They lose access to the org until invited again."
			icon={<UserMinus aria-hidden="true" />}
			onClick={remove}
		/>
	);
}
