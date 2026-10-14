import { Button, Switch } from "@xsocial/ui";
import { type FormEvent, useState } from "react";

import { api, attempt, type Status } from "@/api";

// What a lead gets a day when the limit is first turned on.
const FIRST_LIMIT = 3;

// The most activities of one person engaged with a day through the queue, so a lead with many
// scheduled is engaged with over several days rather than all at once: a switch, off for no
// limit, and once on the number, editable with Save. "Post now" is not held to it. Only while
// the app schedules through Publora: by hand, the user paces themselves.
export function DailyLimit({ status, onChanged }: { status: Status; onChanged: () => void }) {
	async function toggle(next: boolean) {
		await attempt(() => api.setDailyLimit(next ? FIRST_LIMIT : null));
		onChanged();
	}

	if (!status.scheduling) return null;
	return (
		<div className="flex flex-col gap-3 border-hairline-soft border-t pt-3">
			<div className="flex items-start gap-3">
				<div className="flex-1">
					<p className="text-label-sm text-ink">Limit per person a day</p>
					<p className="text-body-sm text-mute">
						At most this many of one lead's posts and comments are engaged with a day, each counted
						once however many parts it has; the rest wait for the next day with room. With 3, ten
						scheduled for one person go out over four days. Post now is not held to it.
					</p>
				</div>
				<Switch
					checked={status.dailyLimit !== null}
					onChange={toggle}
					label="Limit per person a day"
				/>
			</div>
			<LimitField limit={status.dailyLimit} onChanged={onChanged} />
		</div>
	);
}

// The limit's number while it is on. Keyed by the saved limit, so a change saved elsewhere (by
// Claude, say) resets the draft.
function LimitField({ limit, onChanged }: { limit: number | null; onChanged: () => void }) {
	if (limit === null) return null;
	return <LimitForm key={limit} limit={limit} onChanged={onChanged} />;
}

// The draft is kept as typed text, so clearing the field to retype does not snap back.
function LimitForm({ limit, onChanged }: { limit: number; onChanged: () => void }) {
	const [draft, setDraft] = useState(String(limit));
	const typed = Number.parseInt(draft, 10);
	const changed = !Number.isNaN(typed) && typed !== limit;

	async function save(event: FormEvent) {
		event.preventDefault();
		if (await attempt(() => api.setDailyLimit(typed))) onChanged();
	}

	return (
		<form className="flex items-center gap-3" onSubmit={save}>
			<label htmlFor="daily-limit" className="flex-1 text-label-sm text-ink">
				Posts and comments per person a day
			</label>
			<input
				id="daily-limit"
				type="number"
				inputMode="numeric"
				min={1}
				max={50}
				value={draft}
				onChange={(event) => setDraft(event.target.value)}
				className="h-8 w-24 rounded-sm border border-hairline bg-canvas-elevated px-3 text-end text-body-md text-ink tabular-nums focus-visible:outline-2 focus-visible:outline-link"
			/>
			<Button variant="ghost" type="submit" disabled={!changed}>
				Save
			</Button>
		</form>
	);
}
