import { Button, Switch } from "@xsocial/ui";
import { type FormEvent, useState } from "react";

import { api, attempt, type Status } from "@/api";
import { Card } from "@/components/settings/card";
import { monthlyCeiling, quietChecks } from "@/cost";
import { count, dollars } from "@/format";

// What runs may spend on Apify: one budget a day, in US dollars, shared by every run of the
// day, first come first served; and whether comments are collected at all (off until turned on:
// most leads rarely comment).
export function Budgets({ status, onChanged }: { status: Status; onChanged: () => void }) {
	return (
		<Card
			title="Apify budget"
			help="Runs check your leads one by one, the most active and important first, until the day's budget is spent; the rest wait for the next day. A lead with nothing new costs $0.001, each new post $0.002. Runs charts what was spent."
			keywords={["Daily budget", "Collect comments", "cost", "spend", "dollars"]}
		>
			<DailyBudget cents={status.dailyBudgetCents} onChanged={onChanged} />
			<CollectComments enabled={status.collectComments} onChanged={onChanged} />
		</Card>
	);
}

// The daily budget in dollars, editable, with Save, what it can check and the most it can cost a
// month. The draft is kept as typed text, so clearing the field to retype does not snap back to
// a number.
function DailyBudget({ cents, onChanged }: { cents: number; onChanged: () => void }) {
	const [draft, setDraft] = useState((cents / 100).toFixed(2));
	const typed = toCents(draft);
	const changed = typed !== null && typed !== cents;

	async function save(event: FormEvent) {
		event.preventDefault();
		if (typed === null) return;
		if (await attempt(() => api.setDailyBudget(typed))) onChanged();
	}

	return (
		<form className="flex items-center gap-3" onSubmit={save}>
			<label htmlFor="daily-budget" className="flex-1 text-label-sm text-ink">
				Daily budget
				<span className="block text-body-sm font-normal text-mute">
					Up to {count(quietChecks(cents))} leads with nothing new a day · at most{" "}
					{dollars(monthlyCeiling(cents))} a month
				</span>
			</label>
			<div className="flex items-center gap-1.5">
				<span className="text-body-md text-mute" aria-hidden="true">
					$
				</span>
				<input
					id="daily-budget"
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
