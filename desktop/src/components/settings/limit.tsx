import { Switch } from "@xsocial/ui";

import { api, type Status } from "@/api";
import { Row } from "@/components/settings/card";
import { CountField } from "@/components/settings/count";
import { useSaved } from "@/hooks/optimistic/saved";

/** What a lead gets a day when the limit is first turned on, in posts and comments. */
const FIRST_LIMIT = 3;

/** The smallest limit the field offers, in posts and comments a day. */
const MIN_LIMIT = 1;

/** The largest limit the field offers, in posts and comments a day. */
const MAX_LIMIT = 50;

/**
 * The most activities of one person engaged with a day through the queue, so a lead with many
 * scheduled is engaged with over several days rather than all at once: a row with its switch,
 * off for no limit, and once on, a row with the number, editable with Save. "Post now" is not
 * held to it. Only while the app schedules through Publora (`scheduling`, as Publishing shows
 * it): by hand, the user paces themselves. Both are optimistic (saved.ts): the switch turns, the
 * number's row comes or goes, and a number saved shows, at once.
 *
 *   Limit per person a day                                       [ ●]
 *   At most this many of one lead's posts and comments are engaged with a day, …
 *   Posts and comments per person a day                 [ 3 ] (Save)
 */
export function DailyLimit({
	status,
	scheduling,
	onChanged,
}: {
	status: Status;
	/** Whether the app schedules through Publora, as its switch shows it. */
	scheduling: boolean;
	/** Loads the status again, settling once it has. */
	onChanged: () => Promise<void>;
}) {
	const [limit, change] = useSaved({
		saved: status.dailyLimit,
		save: api.setDailyLimit,
		reload: onChanged,
	});

	if (!scheduling) return null;
	return (
		<>
			<Row
				label="Limit per person a day"
				help="At most this many of one lead's posts and comments are engaged with a day, each counted once however many parts it has; the rest wait for the next day with room. With 3, ten scheduled for one person go out over four days. Post now is not held to it."
			>
				<Switch
					checked={limit !== null}
					onChange={(next) => change(next ? FIRST_LIMIT : null)}
					label="Limit per person a day"
				/>
			</Row>
			<LimitField limit={limit} onSave={change} />
		</>
	);
}

/** The limit's number and Save, while it is on. */
function LimitField({ limit, onSave }: { limit: number | null; onSave: (limit: number) => void }) {
	if (limit === null) return null;
	return (
		<Row label="Posts and comments per person a day">
			<CountField
				label="Posts and comments per person a day"
				value={limit}
				min={MIN_LIMIT}
				max={MAX_LIMIT}
				onSave={onSave}
			/>
		</Row>
	);
}
