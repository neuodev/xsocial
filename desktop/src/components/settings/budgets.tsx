import { Button, Switch } from "@xsocial/ui";
import { type FormEvent, useState } from "react";

import { api, attempt, type Status } from "@/api";
import { Card } from "@/components/settings/card";
import { monthlyCeiling, quietChecks } from "@/cost";
import { count, dollars } from "@/format";

// What runs may spend on Apify: one budget per run, in US dollars, which every run, scheduled or
// started by hand, gets in full; and whether comments are collected at all (off until turned on:
// most leads rarely comment).
export function Budgets({ status, onChanged }: { status: Status; onChanged: () => void }) {
	return (
		<Card
			title="Apify budget"
			help="Each run checks your leads one by one, the most active and important first, until its budget is spent; the rest go first in the next run. A lead with nothing new costs $0.001, each new post $0.002. Runs shows how far each run got."
			keywords={["Budget per run", "Collect comments", "cost", "spend", "dollars"]}
		>
			<RunBudget
				cents={status.runBudgetCents}
				runsADay={status.schedule.length}
				onChanged={onChanged}
			/>
			<CollectComments enabled={status.collectComments} onChanged={onChanged} />
		</Card>
	);
}

// The run budget in dollars, editable, with Save, what one run can check and the most the
// scheduled runs can cost a month. The draft is kept as typed text, so clearing the field to
// retype does not snap back to a number.
function RunBudget({
	cents,
	runsADay,
	onChanged,
}: {
	cents: number;
	runsADay: number;
	onChanged: () => void;
}) {
	const [draft, setDraft] = useState((cents / 100).toFixed(2));
	const typed = toCents(draft);
	const changed = typed !== null && typed !== cents;

	async function save(event: FormEvent) {
		event.preventDefault();
		if (typed === null) return;
		if (await attempt(() => api.setRunBudget(typed))) onChanged();
	}

	return (
		<form className="flex items-center gap-3" onSubmit={save}>
			<label htmlFor="run-budget" className="flex-1 text-label-sm text-ink">
				Budget per run
				<span className="block text-body-sm font-normal text-mute">
					Up to {count(quietChecks(cents))} leads with nothing new a run · at most{" "}
					{dollars(monthlyCeiling({ cents, runsADay }))} a month ({runsADay} runs a day)
				</span>
			</label>
			<div className="flex items-center gap-1.5">
				<span className="text-body-md text-mute" aria-hidden="true">
					$
				</span>
				<input
					id="run-budget"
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

// Turns collecting comments on or off, from the next run on.
function CollectComments({ enabled, onChanged }: { enabled: boolean; onChanged: () => void }) {
	async function change(next: boolean) {
		await attempt(() => api.setCollectComments(next));
		onChanged();
	}

	return (
		<div className="flex items-start gap-3 border-hairline-soft border-t pt-3">
			<div className="flex-1">
				<p className="text-label-sm text-ink">Collect comments</p>
				<p className="text-body-sm text-mute">
					What your leads write under other people's posts. Off by default: each lead's comments are
					a second check, costing as much as its posts, and most leads rarely comment.
				</p>
			</div>
			<Switch checked={enabled} onChange={change} label="Collect comments" />
		</div>
	);
}
