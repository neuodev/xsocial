import { Button, Switch } from "@xsocial/ui";
import { type FormEvent, useState } from "react";

import { api, attempt, type Source, type Status } from "@/api";
import { Card } from "@/components/settings/card";
import { monthlyCeiling } from "@/cost";
import { count, dollars } from "@/format";

// What runs may spend on Apify: the posts budget, whether comments are collected at all (off
// until turned on: most leads rarely comment), and their budget once they are. A budget is a
// number of items per run, across every lead; Apify stops the run there.
export function Budgets({ status, onChanged }: { status: Status; onChanged: () => void }) {
	const runsADay = status.schedule.length;
	return (
		<Card
			title="Apify budget"
			help="Each run asks Apify once per source for every lead and stops at its budget. Leads with nothing new cost nothing. About $2 per 1,000 items; Runs charts what was used."
			keywords={["Posts per run", "Collect comments", "Comments per run", "cost", "spend"]}
		>
			<BudgetField
				source="posts"
				label="Posts per run"
				items={status.postsBudget}
				runsADay={runsADay}
				onChanged={onChanged}
			/>
			<CollectComments enabled={status.collectComments} onChanged={onChanged} />
			<CommentsBudget status={status} runsADay={runsADay} onChanged={onChanged} />
		</Card>
	);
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
					What your leads write under other people's posts. Off by default: they cost as much as
					posts and most leads rarely comment.
				</p>
			</div>
			<Switch checked={enabled} onChange={change} label="Collect comments" />
		</div>
	);
}

// The comments budget, only while comments are collected.
function CommentsBudget({
	status,
	runsADay,
	onChanged,
}: {
	status: Status;
	runsADay: number;
	onChanged: () => void;
}) {
	if (!status.collectComments) return null;
	return (
		<BudgetField
			source="comments"
			label="Comments per run"
			items={status.commentsBudget}
			runsADay={runsADay}
			onChanged={onChanged}
		/>
	);
}

// One budget: its number, editable, with Save, and the most it can cost a month. The draft is
// kept as typed text, so clearing the field to retype does not snap back to a number.
function BudgetField({
	source,
	label,
	items,
	runsADay,
	onChanged,
}: {
	source: Source;
	label: string;
	items: number;
	runsADay: number;
	onChanged: () => void;
}) {
	const [draft, setDraft] = useState(String(items));
	const typed = Number.parseInt(draft, 10);
	const changed = !Number.isNaN(typed) && typed !== items;

	async function save(event: FormEvent) {
		event.preventDefault();
		if (await attempt(() => api.setBudget({ source, items: typed }))) onChanged();
	}

	const id = `budget-${source}`;
	return (
		<form className="flex items-center gap-3" onSubmit={save}>
			<label htmlFor={id} className="flex-1 text-label-sm text-ink">
				{label}
				<span className="block text-body-sm font-normal text-mute">
					At most {dollars(monthlyCeiling({ items, runsADay }))} a month ({count(items)} ×{" "}
					{runsADay} runs a day)
				</span>
			</label>
			<input
				id={id}
				type="number"
				inputMode="numeric"
				min={1}
				max={10000}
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
