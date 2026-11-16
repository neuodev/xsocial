import { Button, Switch } from "@xsocial/ui";
import { type FormEvent, useState } from "react";

import { api } from "@/api";
import { Row } from "@/components/settings/card";
import { CountField } from "@/components/settings/count";
import { monthlyCeiling, quietChecks } from "@/cost";
import { count, dollars } from "@/format";
import { useSaved } from "@/hooks/optimistic/saved";

/**
 * What runs may spend on Apify, and what they collect: one budget per run, in US dollars, which
 * every run, scheduled or started by hand, gets in full; how many of each lead's latest posts a
 * run collects; and whether comments are collected at all (off until turned on: most leads
 * rarely comment). Each a row of the Collection page's groups (settings.tsx).
 */

/** Cents in a dollar: 250 cents → 250 / 100 = $2.50. */
const CENTS_PER_DOLLAR = 100;

/** The smallest budget the field offers, in dollars: the native side refuses one below. */
const MIN_BUDGET_DOLLARS = 0.1;

/** The largest budget the field offers, in dollars: the native side refuses one above. */
const MAX_BUDGET_DOLLARS = 50;

/** What the field's arrows step the budget by, in dollars: one cent. */
const BUDGET_STEP_DOLLARS = 0.01;

/** The fewest posts per lead the field offers: the native side refuses fewer. */
const MIN_POSTS_PER_LEAD = 1;

/** The most posts per lead the field offers: the native side refuses more. */
const MAX_POSTS_PER_LEAD = 30;

/**
 * The run budget in dollars, editable, with Save; under its name, what one run can check and the
 * most the scheduled runs can cost a month. The draft is kept as typed text, so clearing the
 * field to retype does not snap back to a number. Saving is optimistic (saved.ts): the line
 * under its name counts with the new budget at once, and Save turns off; a refusal puts the
 * line back, and Save on again, the draft left as typed to fix.
 *
 *   Budget per run                                        $ [ 1.00 ] (Save)
 *   Up to 950 leads with nothing new a run · at most $60.00 a month (2 runs a day)
 */
export function RunBudget({
	cents: saved,
	runsADay,
	onChanged,
}: {
	/** The budget the app has saved, in cents: 100 for $1.00. */
	cents: number;
	/** How many scheduled runs a day: 2 at 08:00 and 13:00. */
	runsADay: number;
	/** Loads the status again, settling once it has. */
	onChanged: () => Promise<void>;
}) {
	const [cents, change] = useSaved({ saved, save: api.setRunBudget, reload: onChanged });
	const [draft, setDraft] = useState((saved / CENTS_PER_DOLLAR).toFixed(2));

	/**
	 * What the field holds in cents, and whether it differs from the budget shown: "2.50" over a
	 * budget of 100 cents → 250, changed.
	 */
	const typed = toCents(draft);
	const changed = typed !== null && typed !== cents;

	/** Saves the budget typed; nothing for what is not an amount. */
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
						min={MIN_BUDGET_DOLLARS}
						max={MAX_BUDGET_DOLLARS}
						step={BUDGET_STEP_DOLLARS}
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

/**
 * A typed amount of dollars as whole cents, rounded, as 1.99 × 100 is 199.00000000000003 in
 * floating point; null for what is not an amount. The native side refuses one below $0.10 or
 * above $50.00, with a toast saying why.
 *
 * | typed  | cents |
 * | ------ | ----- |
 * | "2"    | 200   |
 * | "2.5"  | 250   |
 * | "1.99" | 199   |
 * | ""     | null  |
 * | "-1"   | null  |
 */
export function toCents(typed: string): number | null {
	const amount = Number.parseFloat(typed);
	if (Number.isNaN(amount) || amount < 0) return null;
	return Math.round(amount * CENTS_PER_DOLLAR);
}

/**
 * The most posts a run collects of each lead, its latest, from the next run on; a number saved
 * shows at once (saved.ts).
 *
 *   Posts per lead                                              [ 2 ] (Save)
 *   Each run collects at most this many of a lead's latest posts. …
 */
export function PostsPerLead({
	posts: saved,
	onChanged,
}: {
	/** The most posts per lead, as the app has it saved: 2 by default. */
	posts: number;
	/** Loads the status again, settling once it has. */
	onChanged: () => Promise<void>;
}) {
	const [posts, change] = useSaved({ saved, save: api.setPostsPerLead, reload: onChanged });
	return (
		<Row
			label="Posts per lead"
			help="Each run collects at most this many of a lead's latest posts, leaving older ones out. Fewer stretch the budget to more leads."
		>
			<CountField
				label="Posts per lead"
				value={posts}
				min={MIN_POSTS_PER_LEAD}
				max={MAX_POSTS_PER_LEAD}
				onSave={change}
			/>
		</Row>
	);
}

/**
 * Turns collecting comments on or off, from the next run on; the switch turns at once
 * (saved.ts).
 *
 *   Collect comments                                             [ ●]
 *   What your leads write under other people's posts. …
 */
export function CollectComments({
	enabled: saved,
	onChanged,
}: {
	/** Whether runs collect comments, as the app has it saved. */
	enabled: boolean;
	/** Loads the status again, settling once it has. */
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
