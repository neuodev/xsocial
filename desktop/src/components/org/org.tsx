import type { AccountStanding, Org as OrgOf, Signed, Status } from "@/api";
import { Invitations } from "@/components/org/invitations";
import { Members, ROLE_LABELS } from "@/components/org/members";
import { DefaultOwner } from "@/components/org/owner";
import { Card } from "@/components/settings/card";
import type { Loaded } from "@/hooks/command";

// The org this device works in (`signed.org`), among the user's; null before they create or
// join one.
export function current(signed: Signed): OrgOf | null {
	const org = signed.orgs.find((each) => each.id === signed.org);
	if (org === undefined) return null;
	return org;
}

// The org this device works in, as `account` stands; null while signed out, out of reach of the
// server (the org is unknown then), or in no org.
export function orgOf(account: AccountStanding): OrgOf | null {
	if (account.state !== "signed-in") return null;
	return current(account);
}

// The org this device works in, in Settings after the account: its name and the user's role in
// it, its members, who its new leads go to (owner.tsx), and for an admin, its invitations.
// Joining or creating another is the org switcher's, in the top bar (switcher.tsx). Nothing while
// the server is out of reach (the Account card says so), as the org is then unknown. The app only
// opens in an org (app.tsx, `Door`), so there always is one here otherwise.
//
//   Org
//   Acme · Admin
//   Members          …
//   New leads go to  (Whoever adds them ▾)
//   Invitations      …
export function Org({
	account,
	status,
	onChanged,
}: {
	account: AccountStanding;
	status: Loaded<Status>;
	onChanged: () => void;
}) {
	if (account.state !== "signed-in") return null;
	return (
		<Card
			title="Org"
			help="Your team on Xsocial: its members, and who may invite more. Switch, join or create orgs from the top bar."
		>
			<OrgBody signed={account} status={status} onChanged={onChanged} />
		</Card>
	);
}

function OrgBody({
	signed,
	status,
	onChanged,
}: {
	signed: Signed;
	status: Loaded<Status>;
	onChanged: () => void;
}) {
	const org = current(signed);
	if (org === null) return null;
	return (
		<>
			<p className="text-body-md text-body">
				<span dir="auto" className="text-ink">
					{org.name}
				</span>{" "}
				· {ROLE_LABELS[org.role]}
			</p>
			<Members org={org} userId={signed.user.id} />
			<DefaultOwner org={org} status={status} onChanged={onChanged} />
			<AdminInvitations org={org} />
		</>
	);
}

// Only an admin sees, and makes, the invitations.
function AdminInvitations({ org }: { org: OrgOf }) {
	if (org.role !== "admin") return null;
	return <Invitations org={org} />;
}
