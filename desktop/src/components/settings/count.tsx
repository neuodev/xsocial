import { Button, INPUT } from "@xsocial/ui";
import { type FormEvent, useState } from "react";

/** The base a typed number is read in: decimal, "08" → 8. */
const DECIMAL = 10;

/** A whole number a setting holds: its field's name, the number, its bounds, and saving one. */
type Count = {
	/** The field's name, for screen readers: "Posts per lead". */
	label: string;
	/** The number shown. */
	value: number;
	/** The smallest the field offers; the native side refuses one below. */
	min: number;
	/** The largest the field offers; the native side refuses one above. */
	max: number;
	/** Saves the number typed. */
	onSave: (value: number) => void;
};

/**
 * A whole number to set, as a row's control: its field and Save, on when the number typed
 * differs. Keyed by the number shown, so one saved elsewhere (by Claude, say), or refused,
 * resets the draft.
 *
 *   [ 3 ] (Save)
 */
export function CountField(count: Count) {
	return <CountForm key={count.value} {...count} />;
}

/**
 * The field and Save. The draft is kept as typed text, so clearing it to retype does not snap
 * back.
 */
function CountForm(count: Count) {
	const [draft, setDraft] = useState(String(count.value));

	/** The number typed, and whether it differs from the one shown: "5" over 3 → 5, changed. */
	const typed = Number.parseInt(draft, DECIMAL);
	const changed = !Number.isNaN(typed) && typed !== count.value;

	/** Saves the number typed. */
	function save(event: FormEvent) {
		event.preventDefault();
		count.onSave(typed);
	}

	return (
		<form className="flex items-center gap-3" onSubmit={save}>
			<input
				aria-label={count.label}
				type="number"
				inputMode="numeric"
				min={count.min}
				max={count.max}
				value={draft}
				onChange={(event) => setDraft(event.target.value)}
				className={`${INPUT} w-24 text-end tabular-nums`}
			/>
			<Button variant="ghost" type="submit" disabled={!changed}>
				Save
			</Button>
		</form>
	);
}
