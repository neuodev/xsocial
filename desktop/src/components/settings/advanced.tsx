import { Switch } from "@xsocial/ui";

import { api, attempt, type Status } from "@/api";
import { Card } from "@/components/settings/card";
import type { Loaded } from "@/hooks/command";

// Views for looking under the hood, off until turned on: for now, a button on each proposal that
// opens its transcript, what the AI engine was given and did while writing it. Only what the
// window shows changes: transcripts are kept either way. Nothing while the status loads.
export function Advanced({ status, onChanged }: { status: Loaded<Status>; onChanged: () => void }) {
	if (status.state !== "ready") return null;

	async function change(next: boolean) {
		await attempt(() => api.setAdvanced(next));
		onChanged();
	}

	return (
		<Card title="Advanced" help="For looking under the hood.">
			<div className="flex items-start gap-3">
				<div className="flex-1">
					<p className="text-label-sm text-ink">Show transcripts</p>
					<p className="text-body-sm text-mute">
						A button on each proposal opens what the AI engine was given and did while writing it,
						as JSON: the prompts, the tools it used and every message.
					</p>
				</div>
				<Switch checked={status.data.advanced} onChange={change} label="Show transcripts" />
			</div>
		</Card>
	);
}
