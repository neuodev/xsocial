import { Button, Switch } from "@xsocial/ui";
import { type FormEvent, useState } from "react";

import { api, type Status } from "@/api";
import { Row } from "@/components/settings/card";
import { useSaved } from "@/hooks/optimistic/saved";

/** What a lead gets a day when the limit is first turned on, in posts and comments. */
const FIRST_LIMIT = 3;

/** The smallest limit the field offers, in posts and comments a day. */
const MIN_LIMIT = 1;

/** The largest limit the field offers, in posts and comments a day. */
const MAX_LIMIT = 50;

/** The base the typed limit is read in: decimal, "08" → 8. */
const DECIMAL = 10;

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

/**
 * The limit's number while it is on. Keyed by the limit shown, so a change saved elsewhere (by
 * Claude, say), or one refused, resets the draft.
 */
function LimitField({ limit, onSave }: { limit: number | null; onSave: (limit: number) => void }) {
	if (limit === null) return null;
	return <LimitForm key={limit} limit={limit} onSave={onSave} />;
}

/**
 * The limit's field and Save. The draft is kept as typed text, so clearing the field to retype
 * does not snap back.
 */
function LimitForm({ limit, onSave }: { limit: number; onSave: (limit: number) => void }) {
	const [draft, setDraft] = useState(String(limit));

	/** The number typed, and whether it differs from the limit: "5" over 3 → 5, changed. */
	const typed = Number.parseInt(draft, DECIMAL);
	const changed = !Number.isNaN(typed) && typed !== limit;

	/** Saves the number typed. */
	function save(event: FormEvent) {
		event.preventDefault();
		onSave(typed);
	}

	return (
		<Row label="Posts and comments per person a day">
			<form className="flex items-center gap-3" onSubmit={save}>
				<input
					aria-label="Posts and comments per person a day"
					type="number"
					inputMode="numeric"
					min={MIN_LIMIT}
					max={MAX_LIMIT}
					value={draft}
					onChange={(event) => setDraft(event.target.value)}
					className="h-8 w-24 rounded-sm border border-hairline bg-canvas-elevated px-3 text-end text-body-md text-ink tabular-nums focus-visible:outline-2 focus-visible:outline-link"
				/>
				<Button variant="ghost" type="submit" disabled={!changed}>
					Save
				</Button>
			</form>
		</Row>
	);
}
