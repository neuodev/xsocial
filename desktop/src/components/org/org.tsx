import type { AccountStanding, Org as OrgOf, Signed, Status } from "@/api";
import { Invitations } from "@/components/org/invitations";
import { Members, ROLE_LABELS } from "@/components/org/members";
import { DefaultOwner } from "@/components/org/owner";
import { Group, Row } from "@/components/settings/card";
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

// The org this device works in, Settings' second page: its name and the user's role in it, who
// its new leads go to (owner.tsx), its members (members.tsx), and for an admin, its invitations
// (invitations.tsx). Joining or creating another is the org switcher's, in the sidebar
// (switcher.tsx). Nothing while the server is out of reach (the Account page says so), as the
// org is then unknown. The app only opens in an org (app.tsx, `Door`), so there always is one
// here otherwise.
//
//   Org
//   ┌──────────────────────────────────────────────────────────┐
//   │ Name                                                Acme │
//   ├──────────────────────────────────────────────────────────┤
//   │ Your role                                           Admin │
//   ├──────────────────────────────────────────────────────────┤
//   │ New leads go to                    (Whoever adds them ▾) │
//   └──────────────────────────────────────────────────────────┘
//   Members       ┌ …members… ┐
//   Invitations   ┌ …invite, and those open… ┐   (admins)
export function Org({
	account,
	status,
	onChanged,
}: {
	account: AccountStanding;
	status: Loaded<Status>;
	// Loads the status again, settling once it has.
	onChanged: () => Promise<void>;
}) {
	if (account.state !== "signed-in") return null;
	const org = current(account);
	if (org === null) return null;
	return (
		<>
			<Group
				title="Org"
				help="Your team on Xsocial. Switch, join or create orgs from the sidebar's foot."
			>
				<Row label="Name">
					<span dir="auto" className="max-w-64 truncate text-body-md text-body">
						{org.name}
					</span>
				</Row>
				<Row label="Your role">
					<span className="text-body-md text-body">{ROLE_LABELS[org.role]}</span>
				</Row>
				<DefaultOwner org={org} status={status} onChanged={onChanged} />
			</Group>
			<Members org={org} userId={account.user.id} />
			<AdminInvitations org={org} />
		</>
	);
}

// Only an admin sees, and makes, the invitations.
function AdminInvitations({ org }: { org: OrgOf }) {
	if (org.role !== "admin") return null;
	return <Invitations org={org} />;
}
