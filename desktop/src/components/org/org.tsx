import type { Org as OrgOf, Signed } from "@/api";
import { Invitations } from "@/components/org/invitations";
import { JoinOrCreate } from "@/components/org/join";
import { Members, ROLE_LABELS } from "@/components/org/members";
import { Card } from "@/components/settings/card";
import type { Loaded } from "@/hooks/command";

// The org this device works in (`signed.org`), among the user's; null before they create or
// join one.
export function current(signed: Signed): OrgOf | null {
	const org = signed.orgs.find((each) => each.id === signed.org);
	if (org === undefined) return null;
	return org;
}

// The org this device works in, in Settings after the account, once signed in: its name and the
// user's role in it, its members, and for an admin, its invitations; then joining or creating
// another. Before the user has one, only joining or creating one. Nothing while signed out, or
// while the account loads or is out of reach (the Account card says so).
//
//   Org
//   Acme · Admin
//   Members      …
//   Invitations  …
//   ▸ Join or create another org
export function Org({ account }: { account: Loaded<Signed | null> }) {
	if (account.state !== "ready" || account.data === null) return null;
	return (
		<Card
			title="Org"
			help="Your team on Xsocial: its members, and who may invite more. Switch orgs from the top bar."
			keywords={["team", "members", "invite", "invitation", "role", "admin", "join", "leave"]}
		>
			<OrgBody signed={account.data} />
		</Card>
	);
}

function OrgBody({ signed }: { signed: Signed }) {
	const org = current(signed);
	if (org === null) return <JoinOrCreate />;
	return (
		<>
			<p className="text-body-md text-body">
				<span dir="auto" className="text-ink">
					{org.name}
				</span>{" "}
				· {ROLE_LABELS[org.role]}
			</p>
			<Members org={org} userId={signed.user.id} />
			<AdminInvitations org={org} />
			<Another />
		</>
	);
}

// Only an admin sees, and makes, the invitations.
function AdminInvitations({ org }: { org: OrgOf }) {
	if (org.role !== "admin") return null;
	return <Invitations org={org} />;
}

function Another() {
	return (
		<details className="group border-hairline-soft border-t pt-3">
			<summary className="cursor-pointer text-body-sm text-mute hover:text-ink">
				Join or create another org
			</summary>
			<div className="mt-3">
				<JoinOrCreate />
			</div>
		</details>
	);
}
