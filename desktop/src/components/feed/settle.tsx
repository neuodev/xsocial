import type { ActivityId } from "@xsocial/common";
import { IconButton } from "@xsocial/ui";
import { Check } from "lucide-react";
import { startTransition, useOptimistic } from "react";

import { api } from "@/api";
import { useItem } from "@/hooks/optimistic/item";

/**
 * Settles an activity: the user engaged with it, or chose not to, so it leaves the list it waits
 * on. To review puts it beside its suggestion; Writing beside a suggestion that failed to be
 * written (proposal.tsx), which settling leaves failed, off the list. What is still scheduled for
 * it goes out all the same. `hint` says what it does where it stands.
 *
 * Optimistic (hooks/optimistic/item.ts): the activity leaves its list at once, and the button
 * goes where the activity stays (the Feed), each held until the list loads again; a refusal
 * toasts, and the reload puts them back.
 */
export function Settle({ activityId, hint }: { activityId: ActivityId; hint: string }) {
	const item = useItem();
	const [settled, markSettled] = useOptimistic(false);

	/** Hides the button and takes the activity off its list at once, then settles it. */
	function settle() {
		startTransition(async () => {
			markSettled(true);
			await item.leave(api.settleActivity(activityId));
		});
	}

	if (settled) return null;
	return (
		<IconButton
			label="Settled"
			hint={hint}
			icon={<Check aria-hidden="true" className="size-4" />}
			tone="outline"
			onClick={settle}
		/>
	);
}
