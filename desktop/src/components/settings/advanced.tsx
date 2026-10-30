import { Switch } from "@xsocial/ui";

import { api, type Status } from "@/api";
import { Block, Row } from "@/components/settings/card";
import { useSaved } from "@/components/settings/saved";
import type { Loaded } from "@/hooks/command";

// What the advanced switch shows, each in a line under it. Add one here when a new advanced
// feature checks `useAdvanced()` (hooks/advanced.ts), so the user knows what turning it on does.
const FEATURES = [
	{
		name: "Transcripts",
		what: "a button on each proposal opens what the AI engine was given and did while writing it, as JSON: the prompts, the tools it used and every message.",
	},
	{
		name: "Raw chat messages",
		what: "a button in the agent's header opens the open chat's messages as the app keeps them, as JSON: what you wrote and referenced, each tool the agent called with what it was given and returned, and its answers.",
	},
];

// One switch for every advanced feature, off until turned on: views for looking under the hood,
// listed in a block under its row. Only what the window shows changes: what they show is kept
// either way (a transcript is stored whether or not it is shown). Rows of the App page's System
// group (settings.tsx); nothing while the status loads. The switch is optimistic (saved.ts): it
// turns at once, and the views follow once the status loads again.
//
//   Advanced features                                            [ ●]
//   Features for looking under the hood, hidden until you turn them on.
//   ─────────────────────────────────────────────────────────────────
//   Transcripts: a button on each proposal opens …
export function Advanced({
	status,
	onChanged,
}: {
	status: Loaded<Status>;
	onChanged: () => Promise<void>;
}) {
	if (status.state !== "ready") return null;
	return <AdvancedRows saved={status.data.advanced} onChanged={onChanged} />;
}

// The switch and the features it shows, once the status is loaded.
function AdvancedRows({ saved, onChanged }: { saved: boolean; onChanged: () => Promise<void> }) {
	const [advanced, change] = useSaved({ saved, save: api.setAdvanced, reload: onChanged });
	return (
		<>
			<Row
				label="Advanced features"
				help="Features for looking under the hood, hidden until you turn them on."
			>
				<Switch checked={advanced} onChange={change} label="Show advanced features" />
			</Row>
			<Block>
				<ul className="flex flex-col gap-1">
					{FEATURES.map((feature) => (
						<Feature key={feature.name} feature={feature} />
					))}
				</ul>
			</Block>
		</>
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
