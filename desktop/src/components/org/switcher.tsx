import { Dialog, Menu } from "@xsocial/ui";
import { useState } from "react";

import { type AccountStanding, api, attempt } from "@/api";
import { JoinOrCreate } from "@/components/org/join";
import { current } from "@/components/org/org";

// The org this device works in, at the end of the top bar, opening the user's orgs to switch to
// another, and a dialog to join or create one (join.tsx):
//
//   (Acme ▾)
//   ✓ Acme
//     Neuodev
//   ──────────
//     Join or create an org
//
// Nothing while the server is out of reach (`unreachable`), as the orgs are then unknown.
export function OrgSwitcher({ account }: { account: AccountStanding }) {
	const [joining, setJoining] = useState(false);
	if (account.state !== "signed-in") return null;
	const org = current(account);
	if (org === null) return null;
	const options = account.orgs.map((each) => ({ value: each.id, label: each.name }));
	return (
		<>
			<Menu
				aria-label="Org"
				value={org.id}
				options={options}
				onChange={(id) => attempt(() => api.switchOrg(id))}
				actions={[{ label: "Join or create an org", onClick: () => setJoining(true) }]}
			/>
			<Dialog
				open={joining}
				onOpenChange={setJoining}
				size="small"
				title="Join or create an org"
				description="Join one with the code an admin sent you, or start your own."
			>
				<JoinOrCreate onDone={() => setJoining(false)} />
			</Dialog>
		</>
	);
}
