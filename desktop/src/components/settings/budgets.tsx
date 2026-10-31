import { Button, Switch } from "@xsocial/ui";
import { type FormEvent, useState } from "react";

import { api } from "@/api";
import { Row } from "@/components/settings/card";
import { useSaved } from "@/components/settings/saved";
import { monthlyCeiling, quietChecks } from "@/cost";
import { count, dollars } from "@/format";

// What runs may spend on Apify, and what they collect: one budget per run, in US dollars, which
// every run, scheduled or started by hand, gets in full; and whether comments are collected at
// all (off until turned on: most leads rarely comment). Each a row of the Collection page's
// groups (settings.tsx).

// The run budget in dollars, editable, with Save; under its name, what one run can check and the
// most the scheduled runs can cost a month. The draft is kept as typed text, so clearing the
// field to retype does not snap back to a number. Saving is optimistic (saved.ts): the line
// under its name counts with the new budget at once, and Save turns off; a refusal puts the
// line back, and Save on again, the draft left as typed to fix.
//
//   Budget per run                                        $ [ 1.00 ] (Save)
//   Up to 950 leads with nothing new a run · at most $60.00 a month (2 runs a day)
export function RunBudget({
	cents: saved,
	runsADay,
	onChanged,
}: {
	cents: number;
	runsADay: number;
	onChanged: () => Promise<void>;
}) {
	const [cents, change] = useSaved({ saved, save: api.setRunBudget, reload: onChanged });
	const [draft, setDraft] = useState((saved / 100).toFixed(2));

	// What the field holds in cents, and whether it differs from the budget shown: "2.50" over a
	// budget of 100 cents → 250, changed.
	const typed = toCents(draft);
	const changed = typed !== null && typed !== cents;

	function save(event: FormEvent) {
		event.preventDefault();
		if (typed === null) return;
		change(typed);
	}

	return (
		<Row
			label="Budget per run"
			help={`Up to ${count(quietChecks(cents))} leads with nothing new a run · at most ${dollars(monthlyCeiling({ cents, runsADay }))} a month (${runsADay} runs a day)`}
		>
			<form className="flex items-center gap-3" onSubmit={save}>
				<div className="flex items-center gap-1.5">
					<span className="text-body-md text-mute" aria-hidden="true">
						$
					</span>
					<input
						aria-label="Budget per run"
						type="number"
						inputMode="decimal"
						min={0.1}
						max={50}
						step={0.01}
						value={draft}
						onChange={(event) => setDraft(event.target.value)}
						className="h-8 w-24 rounded-sm border border-hairline bg-canvas-elevated px-3 text-end text-body-md text-ink tabular-nums focus-visible:outline-2 focus-visible:outline-link"
					/>
				</div>
				<Button variant="ghost" type="submit" disabled={!changed}>
					Save
				</Button>
			</form>
		</Row>
	);
}

// A typed amount of dollars as whole cents, rounded, as 1.99 × 100 is 199.00000000000003 in
// floating point; null for what is not an amount. The native side refuses one below $0.10 or
// above $50.00, with a toast saying why.
//
// | typed  | cents |
// | ------ | ----- |
// | "2"    | 200   |
// | "2.5"  | 250   |
// | "1.99" | 199   |
// | ""     | null  |
// | "-1"   | null  |
export function toCents(typed: string): number | null {
	const amount = Number.parseFloat(typed);
	if (Number.isNaN(amount) || amount < 0) return null;
	return Math.round(amount * 100);
}

// Turns collecting comments on or off, from the next run on; the switch turns at once
// (saved.ts).
//
//   Collect comments                                             [ ●]
//   What your leads write under other people's posts. …
export function CollectComments({
	enabled: saved,
	onChanged,
}: {
	enabled: boolean;
	onChanged: () => Promise<void>;
}) {
	const [enabled, change] = useSaved({ saved, save: api.setCollectComments, reload: onChanged });
	return (
		<Row
			label="Collect comments"
			help="What your leads write under other people's posts. Off by default: each lead's comments are a second check, costing as much as its posts, and most leads rarely comment."
		>
			<Switch checked={enabled} onChange={change} label="Collect comments" />
		</Row>
	);
}
