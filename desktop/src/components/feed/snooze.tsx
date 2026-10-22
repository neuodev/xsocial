import { IconButton } from "@xsocial/ui";
import { AlarmClock, Undo2 } from "lucide-react";
import { useState } from "react";

import { api, attempt } from "@/api";
import { upcoming } from "@/format";

// Snoozes an activity out of To review until tomorrow, when it is back on its own: for one to
// leave for another day without settling it, as when one lead posted many times today. Beside
// Settled on each card. Holds still while it goes.
export function Snooze({ activityId }: { activityId: string }) {
	const [busy, setBusy] = useState(false);
	async function snooze() {
		setBusy(true);
		await attempt(() => api.snoozeActivity(activityId));
		setBusy(false);
	}
	return (
		<IconButton
			label="Snooze until tomorrow"
			hint="Takes it off To review until tomorrow, when it is back on its own. Find it meanwhile under Snoozed."
			icon={<AlarmClock aria-hidden="true" className="size-4" />}
			tone="outline"
			disabled={busy}
			onClick={snooze}
		/>
	);
}

// Wakes a snoozed activity: back in To review now rather than when its snooze ends (`until`),
// which its hint says. In the place of Snooze on the cards under Snoozed.
//
//   until Thu 12:00 AM → "Snoozed until Thu 12:00 AM; puts it back in To review now."
export function Wake({ activityId, until }: { activityId: string; until: number | null }) {
	const [busy, setBusy] = useState(false);
	async function wake() {
		setBusy(true);
		await attempt(() => api.wakeActivity(activityId));
		setBusy(false);
	}
	return (
		<IconButton
			label="Back to To review"
			hint={wakeHint(until)}
			icon={<Undo2 aria-hidden="true" className="size-4" />}
			tone="outline"
			disabled={busy}
			onClick={wake}
		/>
	);
}

// What waking does, with when the snooze would end; just what it does for one not snoozed.
function wakeHint(until: number | null): string {
	if (until === null) return "Puts it back in To review now.";
	return `Snoozed until ${upcoming(until)}; puts it back in To review now.`;
}
