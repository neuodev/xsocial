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

export const ROLE_LABELS: Record<OrgRole, string> = { admin: "Admin", member: "Member" };

export const ROLE_OPTIONS = ORG_ROLES.map((role) => ({ value: role, label: ROLE_LABELS[role] }));

// The org's members, a group of their own, each with their role. An admin can change anyone's
// role and remove anyone but themselves; anyone can leave. The server refuses whatever would
// leave the org without an admin, with a toast saying so. Every change is optimistic: it shows at
// once and holds until the members load again (`reload`), which undoes a refused one.
//
//   Members
//   ┌──────────────────────────────────────────────────────────┐
//   │ (JD) Jane Doe  You                   (Admin ▾)  (Leave)  │
//   │      jane@acme.com · Joined Oct 10, 2026, 8:00 AM        │
//   │ (OA) Omar Ali                        (Member ▾)   ⊖      │
//   │      omar@acme.com · Joined Oct 12, 2026, 9:30 AM        │
//   └──────────────────────────────────────────────────────────┘
export function Members({ org, userId }: { org: Org; userId: string }) {
	const [members, reload] = useCommand(() => api.orgMembers(org.id), org.id);
	return (
		<Group title="Members" help="Who works in the org, and what each may do.">
			<Block>
				<MemberList members={members} org={org} userId={userId} reload={reload} />
			</Block>
		</Group>
	);
}

type Listing = { org: Org; userId: string; reload: () => Promise<void> };

function MemberList({ members, ...listing }: { members: Loaded<Member[]> } & Listing) {
	if (members.state === "loading") {
		return <Skeleton className="h-16 w-full" label="Loading the members" />;
	}
	if (members.state === "failed") return <Unavailable what="the members" />;
	return <Listed members={members.data} {...listing} />;
}

// The members loaded, less those being removed: one removed (or leaving) goes at once, and comes
// back if the server refuses, as the members load again.
function Listed({ members, org, userId, reload }: { members: Member[] } & Listing) {
	const [gone, hide] = useOptimistic<ReadonlySet<string>, string>(
		new Set(),
		(was, id) => new Set([...was, id]),
	);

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

// One member: their disc and name, their email and when they joined under it, their role, and
// leaving or removing them.
//
//   (JD) Jane Doe  You                                   (Admin ▾)  (Leave)
//        jane@acme.com · Joined 3 Oct 2026
function MemberItem({
	member,
	org,
	you,
	reload,
	onRemove,
}: {
	member: Member;
	org: Org;
	you: boolean;
	reload: () => Promise<void>;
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

function You({ you }: { you: boolean }) {
	if (!you) return null;
	return (
		<span className="shrink-0 rounded-full bg-hairline-soft px-2 text-eyebrow text-body">You</span>
	);
}

// The member's role: a menu to change it for an admin, its name for anyone else.
function RoleOf({
	member,
	org,
	reload,
}: {
	member: Member;
	org: Org;
	reload: () => Promise<void>;
}) {
	if (org.role !== "admin") {
		return <span className="text-body-sm text-body">{ROLE_LABELS[member.role]}</span>;
	}
	return <RoleMenu member={member} org={org} reload={reload} />;
}

// An admin's menu of a member's role. Optimistic (hooks/optimistic/saved.ts): the role picked shows at
// once and holds until the members load again; refused (the org's last admin), it goes back.
function RoleMenu({
	member,
	org,
	reload,
}: {
	member: Member;
	org: Org;
	reload: () => Promise<void>;
}) {
	const [role, change] = useSaved<OrgRole>({
		saved: member.role,
		save: (picked) => api.setMemberRole({ org: org.id, user: member.userId, role: picked }),
		reload,
	});
	// The menu's value as a role; anything else it can't say is left alone.
	function pick(value: string) {
		const picked = ORG_ROLES.find((each) => each === value);
		if (picked === undefined) return;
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

// Leave for the user's own row; for an admin, removing anyone else; nothing otherwise.
function Remove({
	member,
	org,
	you,
	onRemove,
}: {
	member: Member;
	org: Org;
	you: boolean;
	onRemove: () => void;
}) {
	if (you) {
		return (
			<Button variant="ghost" onClick={onRemove}>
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
			onClick={onRemove}
		/>
	);
}
