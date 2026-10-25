import { safeAsync } from "@xsocial/common";
import { Button, IconButton, Menu, Skeleton } from "@xsocial/ui";
import { X } from "lucide-react";
import { type FormEvent, useState } from "react";

import { api, attempt, type Invitation, type Made, ORG_ROLES, type Org, type OrgRole } from "@/api";
import { Field } from "@/components/account/field";
import { Snippet } from "@/components/common/snippet";
import { Unavailable } from "@/components/common/unavailable";
import { ROLE_LABELS, ROLE_OPTIONS } from "@/components/org/members";
import { Block, Group } from "@/components/settings/card";
import { ahead, date } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { toast } from "@/toasts";

// An admin's invitations to the org: making one for an email, with the role it gives, whose code
// (5 digits) shows once, here, to send to the person invited; and the ones still open, each to
// take back. A code works once, for a week, for that email only: it makes their account, with
// only a password to choose, or joins the org if they have one.
//
//   Invitations
//   ┌──────────────────────────────────────────────────────────────────────┐
//   │ Invite                                                               │
//   │ Email [omar@acme.com    ]  as (Member ▾)  (Invite)                   │
//   ├──────────────────────────────────────────────────────────────────────┤
//   │ Open                                                                 │
//   │ omar@acme.com · Member · by jane@acme.com · expires in 7 days      × │
//   └──────────────────────────────────────────────────────────────────────┘
export function Invitations({ org }: { org: Org }) {
	const [invitations] = useCommand(() => api.orgInvitations(org.id), org.id);
	return (
		<Group title="Invitations" help="A code works once, for a week, for the email it was made for.">
			<Block label="Invite">
				<Invite org={org} />
			</Block>
			<Block label="Open">
				<OpenList invitations={invitations} org={org} />
			</Block>
		</Group>
	);
}

// The form to make one, or, once made, its code until the admin is done with it.
function Invite({ org }: { org: Org }) {
	const [email, setEmail] = useState("");
	const [role, setRole] = useState<OrgRole>("member");
	const [made, setMade] = useState<Made | null>(null);
	const [busy, setBusy] = useState(false);

	// A failure raises a toast saying why, and keeps the form.
	async function make(event: FormEvent) {
		event.preventDefault();
		setBusy(true);
		const result = await safeAsync(() => api.invite({ org: org.id, email, role }));
		setBusy(false);
		const error = result.error();
		if (error) return toast(error.message);
		setMade(result.unwrap());
		setEmail("");
	}

	function pick(value: string) {
		const picked = ORG_ROLES.find((each) => each === value);
		if (picked !== undefined) setRole(picked);
	}

	if (made !== null) return <Code made={made} onDone={() => setMade(null)} />;
	return (
		<form onSubmit={make} className="flex flex-wrap items-end gap-3">
			<div className="min-w-48 flex-1">
				<Field
					label="Email"
					type="email"
					autoComplete="off"
					spellCheck={false}
					required
					value={email}
					onChange={setEmail}
					placeholder="omar@acme.com"
				/>
			</div>
			<Menu aria-label="Role to invite as" value={role} options={ROLE_OPTIONS} onChange={pick} />
			<Button variant="primary" type="submit" disabled={email.trim() === ""} busy={busy}>
				Invite
			</Button>
		</form>
	);
}

// The code just made: shown this once, so the admin copies it before moving on.
function Code({ made, onDone }: { made: Made; onDone: () => void }) {
	return (
		<div className="flex flex-col gap-3">
			<Snippet
				label={`Send this code to ${made.email}, invited as ${ROLE_LABELS[made.role].toLowerCase()}. It works once, for their email only, until ${date(made.expiresAt)}, and won't be shown again.`}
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
				{invitation.email} · {ROLE_LABELS[invitation.role]} · by {invitation.createdBy} · expires{" "}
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
