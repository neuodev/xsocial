import { Switch } from "@xsocial/ui";

import { api, attempt, type Status } from "@/api";
import { Card } from "@/components/settings/card";
import type { Loaded } from "@/hooks/command";

// What the advanced switch shows, each in a line under it. Add one here when a new advanced
// feature checks `useAdvanced()` (hooks/advanced.ts), so the user knows what turning it on does.
const FEATURES = [
	{
		name: "Transcripts",
		what: "a button on each proposal opens what the AI engine was given and did while writing it, as JSON: the prompts, the tools it used and every message.",
	},
];

// One switch for every advanced feature, off until turned on: views for looking under the hood,
// listed under it. Only what the window shows changes: what they show is kept either way (a
// transcript is stored whether or not it is shown). Nothing while the status loads.
//
//   Advanced
//   Features for looking under the hood, hidden until you turn them on.
//   Show advanced features                                      [ ●]
//   ─────────────────────────────────────────────────────────────────
//   Transcripts: a button on each proposal opens …
export function Advanced({ status, onChanged }: { status: Loaded<Status>; onChanged: () => void }) {
	if (status.state !== "ready") return null;

	async function change(next: boolean) {
		await attempt(() => api.setAdvanced(next));
		onChanged();
	}

	return (
		<Card
			title="Advanced"
			help="Features for looking under the hood, hidden until you turn them on."
			keywords={["Show advanced features", ...FEATURES.map((feature) => feature.name)]}
		>
			<div className="flex items-center gap-3">
				<p className="flex-1 text-label-sm text-ink">Show advanced features</p>
				<Switch checked={status.data.advanced} onChange={change} label="Show advanced features" />
			</div>
			<ul className="flex flex-col gap-1 border-hairline-soft border-t pt-3">
				{FEATURES.map((feature) => (
					<Feature key={feature.name} feature={feature} />
				))}
			</ul>
		</Card>
	);
}

// "Transcripts: a button on each proposal opens …", the name in ink.
function Feature({ feature }: { feature: { name: string; what: string } }) {
	return (
		<li className="text-body-sm text-mute">
			<span className="text-ink">{feature.name}</span>: {feature.what}
		</li>
	);
}
