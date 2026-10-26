import { IconButton } from "@xsocial/ui";
import { Archive as ArchiveIcon, ArchiveRestore, Trash2 } from "lucide-react";
import { type ReactNode, useState } from "react";

import { type ActivityCard, api, attempt } from "@/api";

// Archives an activity out of To review (or Snoozed) onto Archived, until the user unarchives or
// deletes it: for one they won't engage with but want to keep. Beside Snooze on each card. Holds
// still while it goes.
export function Archive({ activityId }: { activityId: string }) {
	return (
		<Act
			label="Archive"
			hint="Takes it off To review, under Archived until you unarchive or delete it. What is scheduled for it still goes out."
			icon={<ArchiveIcon aria-hidden="true" className="size-4" />}
			act={() => api.archiveActivity(activityId)}
		/>
	);
}

// Unarchives an activity: back in To review now. On each card under Archived.
export function Unarchive({ activityId }: { activityId: string }) {
	return (
		<Act
			label="Unarchive"
			hint="Puts it back in To review now."
			icon={<ArchiveRestore aria-hidden="true" className="size-4" />}
			act={() => api.unarchiveActivity(activityId)}
		/>
	);
}

// Deletes an archived activity for good: out of every list, the feed and its lead's profile
// too, and never collected again. Only under Archived, so deleting takes two steps.
export function Delete({ activityId }: { activityId: string }) {
	return (
		<Act
			label="Delete"
			hint="Deletes it for good: out of every list, the feed and its lead's profile. A run never brings it back."
			icon={<Trash2 aria-hidden="true" className="size-4" />}
			act={() => api.deleteActivity(activityId)}
		/>
	);
}

// One of the card's outlined icon buttons, which does `act` once per click and holds still while
// it goes; a refusal shows as a toast (`attempt`).
function Act({
	label,
	hint,
	icon,
	act,
}: {
	label: string;
	hint: string;
	icon: ReactNode;
	act: () => Promise<ActivityCard>;
}) {
	const [busy, setBusy] = useState(false);
	async function run() {
		setBusy(true);
		await attempt(act);
		setBusy(false);
	}
	return (
		<IconButton
			label={label}
			hint={hint}
			icon={icon}
			tone="outline"
			disabled={busy}
			onClick={run}
		/>
	);
}
