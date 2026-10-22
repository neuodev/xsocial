import { Menu } from "@xsocial/ui";

import { type AccountStanding, api, attempt } from "@/api";
import { current } from "@/components/org/org";

// The org this device works in, at the end of the top bar, opening the user's orgs to switch to
// another, and Settings to join or create one:
//
//   (Acme ▾)
//   ✓ Acme
//     Neuodev
//   ──────────
//     Join or create an org
//
// Nothing while the server is out of reach (`unreachable`), as the orgs are then unknown.
export function OrgSwitcher({
	account,
	onSettings,
}: {
	account: AccountStanding;
	onSettings: () => void;
}) {
	if (account.state !== "signed-in") return null;
	const org = current(account);
	if (org === null) return null;
	const options = account.orgs.map((each) => ({ value: each.id, label: each.name }));
	return (
		<Menu
			aria-label="Org"
			value={org.id}
			options={options}
			onChange={(id) => attempt(() => api.switchOrg(id))}
			actions={[{ label: "Join or create an org", onClick: onSettings }]}
		/>
	);
}
