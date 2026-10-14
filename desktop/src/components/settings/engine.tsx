import { Pill } from "@xsocial/ui";
import type { ReactNode } from "react";

import { api, attempt, EFFORTS, type Effort, MODELS, type Model, type Status } from "@/api";

// What each model is, as its pill and the line under the pills say it.
const MODEL_LOOKS: Record<Model, { label: string; help: string }> = {
	"claude-sonnet-5-5": { label: "Sonnet 5.5", help: "Fast and able: the default." },
	"claude-opus-5-5": {
		label: "Opus 5.5",
		help: "More capable, slower and heavier on your plan.",
	},
	"claude-fable-5-1": {
		label: "Fable 5.1",
		help: "The most capable, the slowest and heaviest on your plan.",
	},
	"claude-haiku-5-5": { label: "Haiku 5.5", help: "The fastest and lightest, for simple posts." },
};

const EFFORT_LABELS: Record<Effort, string> = {
	low: "Low",
	medium: "Medium",
	high: "High",
	xhigh: "Extra high",
	max: "Max",
};

// Which model the AI engine answers with and how hard it thinks, each a row of pills, Sonnet 5.5
// and High until the user picks others. Applies to the suggestions written and the agent's
// answers from then on, as one under way finishes as it started.
//
//   Model     (Sonnet 5.5) (Opus 5.5) (Fable 5.1) (Haiku 5.5)
//             Fast and able: the default.
//   Thinking  (Low) (Medium) (High) (Extra high) (Max)
export function EngineChoice({ status, onChanged }: { status: Status; onChanged: () => void }) {
	async function pickModel(model: Model) {
		if (await attempt(() => api.setModel(model))) onChanged();
	}
	async function pickEffort(effort: Effort) {
		if (await attempt(() => api.setEffort(effort))) onChanged();
	}
	return (
		<div className="flex flex-col gap-4 border-hairline-soft border-t pt-3">
			<Row title="Model" help={MODEL_LOOKS[status.model].help}>
				{MODELS.map((model) => (
					<Pill
						key={model}
						label={MODEL_LOOKS[model].label}
						active={model === status.model}
						onClick={() => pickModel(model)}
					/>
				))}
			</Row>
			<Row
				title="Thinking"
				help="More thinking writes better suggestions, slower and heavier on your plan."
			>
				{EFFORTS.map((effort) => (
					<Pill
						key={effort}
						label={EFFORT_LABELS[effort]}
						active={effort === status.effort}
						onClick={() => pickEffort(effort)}
					/>
				))}
			</Row>
		</div>
	);
}

function Row({ title, help, children }: { title: string; help: string; children: ReactNode }) {
	return (
		<div className="flex flex-col gap-2">
			<p className="text-label-sm text-ink">{title}</p>
			<div className="flex flex-wrap gap-2">{children}</div>
			<p className="text-body-sm text-mute">{help}</p>
		</div>
	);
}
