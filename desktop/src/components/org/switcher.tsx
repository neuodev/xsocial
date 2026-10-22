import { Menu } from "@xsocial/ui";

import { api, attempt, type Signed } from "@/api";
import { current } from "@/components/org/org";
import type { Loaded } from "@/hooks/command";

// The org this device works in, at the end of the top bar, opening the user's orgs to switch to
// another, and Settings to join or create one:
//
//   (Acme ▾)
//   ✓ Acme
//     Neuodev
//   ──────────
//     Join or create an org
//
// Nothing while signed out, before the user has an org, or while the account loads or is out of
// reach; Settings' Account card has those.
export function OrgSwitcher({
	account,
	onSettings,
}: {
	account: Loaded<Signed | null>;
	onSettings: () => void;
}) {
	if (account.state !== "ready" || account.data === null) return null;
	const org = current(account.data);
	if (org === null) return null;
	const options = account.data.orgs.map((each) => ({ value: each.id, label: each.name }));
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
