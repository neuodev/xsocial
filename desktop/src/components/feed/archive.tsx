import type { ActivityId } from "@xsocial/common";
import { IconButton } from "@xsocial/ui";
import { Archive as ArchiveIcon, ArchiveRestore, Trash2 } from "lucide-react";
import { type ReactNode, startTransition } from "react";

import { type ActivityCard, api } from "@/api";
import { useItem } from "@/hooks/optimistic/item";

/**
 * Archives an activity out of To review (or Snoozed) onto Archived, until the user unarchives or
 * deletes it: for one they won't engage with but want to keep. Beside Snooze on each card.
 */
export function Archive({ activityId }: { activityId: ActivityId }) {
	return (
		<Act
			label="Archive"
			hint="Takes it off To review, under Archived until you unarchive or delete it. What is scheduled for it still goes out."
			icon={<ArchiveIcon aria-hidden="true" className="size-4" />}
			act={() => api.archiveActivity(activityId)}
		/>
	);
}

/** Unarchives an activity: back in To review now. On each card under Archived. */
export function Unarchive({ activityId }: { activityId: ActivityId }) {
	return (
		<Act
			label="Unarchive"
			hint="Puts it back in To review now."
			icon={<ArchiveRestore aria-hidden="true" className="size-4" />}
			act={() => api.unarchiveActivity(activityId)}
		/>
	);
}

/**
 * Deletes an archived activity for good: out of every list, the feed and its lead's profile too,
 * and never collected again. Only under Archived, so deleting takes two steps.
 */
export function Delete({ activityId }: { activityId: ActivityId }) {
	return (
		<Act
			label="Delete"
			hint="Deletes it for good: out of every list, the feed and its lead's profile. A run never brings it back."
			icon={<Trash2 aria-hidden="true" className="size-4" />}
			act={() => api.deleteActivity(activityId)}
		/>
	);
}

/**
 * One of the card's outlined icon buttons, which does `act` when pressed, optimistically
 * (hooks/optimistic/item.ts): the activity leaves the list it is on at once, held out until the
 * list loads again; a refusal toasts, and the reload puts it back.
 */
function Act({
	label,
	hint,
	icon,
	act,
}: {
	label: string;
	hint: string;
	icon: ReactNode;
	/** Asks the app for it, once pressed. */
	act: () => Promise<ActivityCard>;
}) {
	const item = useItem();
	return (
		<IconButton
			label={label}
			hint={hint}
			icon={icon}
			tone="outline"
			onClick={() => startTransition(() => item.leave(act()))}
		/>
	);
}
