import { Dialog, Menu } from "@xsocial/ui";
import { useState } from "react";

import { type AccountStanding, api, toastFailure } from "@/api";
import { JoinOrCreate } from "@/components/org/join";
import { current } from "@/components/org/org";

// The org this device works in, a row at the sidebar's foot, opening the user's orgs to switch to
// another, and a dialog to join or create one (join.tsx):
//
//   [A] Acme ▾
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
	const orgs = account.orgs;
	const options = orgs.map((each) => ({ value: each.id, label: each.name }));

	/** Works in the org picked, found by its menu value; none for one no longer listed. */
	function pick(value: string) {
		const picked = orgs.find((each) => each.id === value);
		if (picked !== undefined) toastFailure(api.switchOrg(picked.id));
	}

	return (
		<>
			<Menu
				aria-label="Org"
				look="row"
				icon={<OrgMark name={org.name} />}
				value={org.id}
				options={options}
				onChange={pick}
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

// The org's mark, Linear-style: its first letter on a small ink square, "[A]" for Acme, centred
// on the sidebar's icon column (a step bigger than its 16px icons, so the letter reads).
// Decorative: the org's name follows it.
function OrgMark({ name }: { name: string }) {
	const letter = Array.from(name.trim()).at(0);
	if (letter === undefined) return null;
	return (
		<span
			aria-hidden="true"
			className="-ms-0.5 flex size-5 shrink-0 items-center justify-center rounded-sm bg-primary text-eyebrow text-on-primary"
		>
			{letter.toUpperCase()}
		</span>
	);
}
