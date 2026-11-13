import type { ActivityId } from "@xsocial/common";
import { IconButton } from "@xsocial/ui";
import { AlarmClock, Undo2 } from "lucide-react";
import { startTransition } from "react";

import { api } from "@/api";
import { upcoming } from "@/format";
import { useItem } from "@/hooks/optimistic/item";

/**
 * Snoozes an activity out of To review until tomorrow, when it is back on its own: for one to
 * leave for another day without settling it, as when one lead posted many times today. Beside
 * Settled on each card. Optimistic (hooks/optimistic/item.ts): the activity leaves To review at
 * once, held out until the list loads again, which puts it back if the app refused.
 */
export function Snooze({ activityId }: { activityId: ActivityId }) {
	const item = useItem();
	return (
		<IconButton
			label="Snooze until tomorrow"
			hint="Takes it off To review until tomorrow, when it is back on its own. Find it meanwhile under Snoozed."
			icon={<AlarmClock aria-hidden="true" className="size-4" />}
			tone="outline"
			onClick={() => startTransition(() => item.leave(api.snoozeActivity(activityId)))}
		/>
	);
}

/**
 * Wakes a snoozed activity: back in To review now rather than when its snooze ends (`until`),
 * which its hint says. In the place of Snooze on the cards under Snoozed, which it leaves at once
 * (hooks/optimistic/item.ts), as Snooze leaves To review.
 *
 *   until Thu 12:00 AM → "Snoozed until Thu 12:00 AM; puts it back in To review now."
 */
export function Wake({ activityId, until }: { activityId: ActivityId; until: number | null }) {
	const item = useItem();
	return (
		<IconButton
			label="Back to To review"
			hint={wakeHint(until)}
			icon={<Undo2 aria-hidden="true" className="size-4" />}
			tone="outline"
			onClick={() => startTransition(() => item.leave(api.wakeActivity(activityId)))}
		/>
	);
}

/** What waking does, with when the snooze would end; just what it does for one not snoozed. */
function wakeHint(until: number | null): string {
	if (until === null) return "Puts it back in To review now.";
	return `Snoozed until ${upcoming(until)}; puts it back in To review now.`;
}
