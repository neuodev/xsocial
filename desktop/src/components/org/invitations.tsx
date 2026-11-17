import { type InvitationId, safe } from "@xsocial/common";
import { Button, IconButton, Menu, Skeleton } from "@xsocial/ui";
import { X } from "lucide-react";
import { type FormEvent, startTransition, useOptimistic, useState } from "react";

import { api, type Invitation, type Made, type Org, type OrgRole, toastFailure } from "@/api";
import { Field } from "@/components/account/field";
import { Snippet } from "@/components/common/snippet";
import { Unavailable } from "@/components/common/unavailable";
import { ROLE_LABELS, ROLE_OPTIONS, roleOf } from "@/components/org/members";
import { Block, Group } from "@/components/settings/card";
import { ahead, date } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { toast } from "@/toasts";

/**
 * An admin's invitations to the org: making one for an email, with the role it gives, whose code
 * (5 digits) shows once, here, to send to the person invited; and the ones still open, each to
 * take back. A code works once, for a week, for that email only: it makes their account, with
 * only a password to choose, or joins the org if they have one.
 *
 *   Invitations
 *   ┌──────────────────────────────────────────────────────────────────────┐
 *   │ Invite                                                               │
 *   │ Email [omar@acme.com    ]  as (Member ▾)  (Invite)                   │
 *   ├──────────────────────────────────────────────────────────────────────┤
 *   │ Open                                                                 │
 *   │ omar@acme.com · Member · by jane@acme.com · expires in 7 days      × │
 *   └──────────────────────────────────────────────────────────────────────┘
 *
 * Making one waits on the app, as what it shows is the code the app makes. Taking one back is
 * optimistic: it leaves the list at once, held until the invitations load again, which lists it
 * again if the app refused.
 */
export function Invitations({ org }: { org: Org }) {
	const [loadedInvitations, reload] = useCommand(() => api.orgInvitations(org.id), org.id, {
		topics: ["members"],
	});
	const [invitations, hide] = useOptimistic(loadedInvitations, withoutInvitation);

	/**
	 * Takes the invitation `id` off the list at once, takes it back, then holds that until the
	 * invitations have loaded again.
	 */
	function revoke(id: InvitationId) {
		startTransition(async () => {
			hide(id);
			await toastFailure(api.revokeInvitation({ org: org.id, id }));
			await reload();
		});
	}

	return (
		<Group title="Invitations" help="A code works once, for a week, for the email it was made for.">
			<Block label="Invite">
				<Invite org={org} />
			</Block>
			<Block label="Open">
				<OpenList invitations={invitations} onRevoke={revoke} />
			</Block>
		</Group>
	);
}

/** The form to make one, or, once made, its code until the admin is done with it. */
function Invite({ org }: { org: Org }) {
	const [email, setEmail] = useState("");
	const [role, setRole] = useState<OrgRole>("member");
	const [made, setMade] = useState<Made | null>(null);
	const [busy, setBusy] = useState(false);

	/**
	 * Makes the invitation, showing its code and clearing the email; a failure raises a toast
	 * saying why, and keeps the form.
	 */
	async function make(event: FormEvent) {
		event.preventDefault();
		setBusy(true);
		const result = await safe(api.invite({ org: org.id, email, role }));
		setBusy(false);
		if (result.errored()) return toast(result.error().message);
		setMade(result.unwrap());
		setEmail("");
	}

	/** Invites as the role picked; anything the menu can't say as a role is left alone. */
	function pick(value: string) {
		const picked = roleOf(value);
		if (picked !== null) setRole(picked);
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

/** The code just made: shown this once, so the admin copies it before moving on. */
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

/**
 * The invitations but the one `revoked`; still loading or failed, as they are.
 *
 *   [omar, sara] without omar's → [sara]
 */
function withoutInvitation(
	invitations: Loaded<Invitation[]>,
	revoked: InvitationId,
): Loaded<Invitation[]> {
	if (invitations.state !== "ready") return invitations;
	return { state: "ready", data: invitations.data.filter((each) => each.id !== revoked) };
}

/** The open invitations once they load, their shape while they do, or a line saying none are. */
function OpenList({
	invitations,
	onRevoke,
}: {
	/** The open invitations, as shown. */
	invitations: Loaded<Invitation[]>;
	/** Takes back the invitation of this id. */
	onRevoke: (id: InvitationId) => void;
}) {
	if (invitations.state === "loading")
		return <Skeleton className="h-8 w-full" label="Loading the invitations" />;
	if (invitations.state === "failed") return <Unavailable what="the invitations" />;
	if (invitations.data.length === 0)
		return <p className="text-body-sm text-mute">No open invitations.</p>;
	return (
		<ul className="flex flex-col gap-2">
			{invitations.data.map((invitation) => (
				<InvitationItem key={invitation.id} invitation={invitation} onRevoke={onRevoke} />
			))}
		</ul>
	);
}

/**
 * One open invitation: who it is for, the role it gives, who made it and when it expires, and
 * taking it back.
 *
 *   omar@acme.com · Member · by jane@acme.com · expires in 7 days      ×
 */
function InvitationItem({
	invitation,
	onRevoke,
}: {
	/** The invitation it shows. */
	invitation: Invitation;
	/** Takes back the invitation of this id. */
	onRevoke: (id: InvitationId) => void;
}) {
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
				onClick={() => onRevoke(invitation.id)}
			/>
		</li>
	);
}
