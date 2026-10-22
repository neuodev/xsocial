import { safeAsync } from "@xsocial/common";
import { Button, IconButton, Menu, Skeleton } from "@xsocial/ui";
import { X } from "lucide-react";
import { useState } from "react";

import { api, attempt, type Invitation, type Made, ORG_ROLES, type Org, type OrgRole } from "@/api";
import { Snippet } from "@/components/common/snippet";
import { Unavailable } from "@/components/common/unavailable";
import { ROLE_LABELS, ROLE_OPTIONS } from "@/components/org/members";
import { ahead, date } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { toast } from "@/toasts";

// An admin's invitations to the org: making one, with the role it gives, whose code shows once,
// here, to send to the person invited; and the ones still open, each to take back. A code works
// once, for a week; it makes an account for someone new, or joins the org for someone who has one.
//
//   Invite as (Member ▾)  (Make an invitation)
//   Member · by jane@acme.com · expires in 7 days                  ×
export function Invitations({ org }: { org: Org }) {
	const [invitations] = useCommand(() => api.orgInvitations(org.id), org.id);
	return (
		<div className="flex flex-col gap-3 border-hairline-soft border-t pt-3">
			<p className="text-label-sm text-ink">Invitations</p>
			<Invite org={org} />
			<OpenList invitations={invitations} org={org} />
		</div>
	);
}

// The form to make one, or, once made, its code until the admin is done with it.
function Invite({ org }: { org: Org }) {
	const [role, setRole] = useState<OrgRole>("member");
	const [made, setMade] = useState<Made | null>(null);
	const [busy, setBusy] = useState(false);

	// A failure raises a toast saying why, and keeps the form.
	async function make() {
		setBusy(true);
		const result = await safeAsync(() => api.invite({ org: org.id, role }));
		setBusy(false);
		const error = result.error();
		if (error) return toast(error.message);
		setMade(result.unwrap());
	}

	function pick(value: string) {
		const picked = ORG_ROLES.find((each) => each === value);
		if (picked !== undefined) setRole(picked);
	}

	if (made !== null) return <Code made={made} onDone={() => setMade(null)} />;
	return (
		<div className="flex flex-wrap items-center gap-3">
			<span className="text-body-md text-body">Invite as</span>
			<Menu aria-label="Role to invite as" value={role} options={ROLE_OPTIONS} onChange={pick} />
			<Button variant="primary" busy={busy} onClick={make}>
				Make an invitation
			</Button>
		</div>
	);
}

// The code just made: shown this once, so the admin copies it before moving on.
function Code({ made, onDone }: { made: Made; onDone: () => void }) {
	return (
		<div className="flex flex-col gap-3">
			<Snippet
				label={`Send this code to the person you're inviting as ${ROLE_LABELS[made.role].toLowerCase()}. It works once, until ${date(made.expiresAt)}, and won't be shown again.`}
				text={made.code}
			/>
			<div>
				<Button variant="ghost" onClick={onDone}>
					Done
				</Button>
			</div>
		</div>
	);
}

function OpenList({ invitations, org }: { invitations: Loaded<Invitation[]>; org: Org }) {
	if (invitations.state === "loading") {
		return <Skeleton className="h-8 w-full" label="Loading the invitations" />;
	}
	if (invitations.state === "failed") return <Unavailable what="the invitations" />;
	if (invitations.data.length === 0) {
		return <p className="text-body-sm text-mute">No open invitations.</p>;
	}
	return (
		<ul className="flex flex-col gap-2">
			{invitations.data.map((invitation) => (
				<InvitationItem key={invitation.id} invitation={invitation} org={org} />
			))}
		</ul>
	);
}

function InvitationItem({ invitation, org }: { invitation: Invitation; org: Org }) {
	return (
		<li className="flex items-center gap-3">
			<p className="min-w-0 flex-1 truncate text-body-sm text-body">
				{ROLE_LABELS[invitation.role]} · by {invitation.createdBy} · expires{" "}
				{ahead(invitation.expiresAt, Date.now())}
			</p>
			<IconButton
				label="Take back this invitation"
				hint="Its code stops working."
				icon={<X aria-hidden="true" />}
				onClick={() => attempt(() => api.revokeInvitation({ org: org.id, id: invitation.id }))}
			/>
		</li>
	);
}
