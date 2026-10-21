import { IconButton } from "@xsocial/ui";
import { Check } from "lucide-react";
import { useState } from "react";

import { api, attempt } from "@/api";

// Settles an activity: the user engaged with it, or chose not to, so it leaves the list it waits
// on. To review puts it beside its suggestion; Writing beside a suggestion that failed to be
// written (proposal.tsx), which settling leaves failed, off the list. What is still scheduled for
// it goes out all the same. `hint` says what it does where it stands. Holds still while it goes.
export function Settle({ activityId, hint }: { activityId: string; hint: string }) {
	const [busy, setBusy] = useState(false);
	async function settle() {
		setBusy(true);
		await attempt(() => api.settleActivity(activityId));
		setBusy(false);
	}
	return (
		<IconButton
			label="Settled"
			hint={hint}
			icon={<Check aria-hidden="true" className="size-4" />}
			tone="outline"
			disabled={busy}
			onClick={settle}
		/>
	);
}
