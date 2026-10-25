import { Menu } from "@xsocial/ui";

import { api, attempt, EFFORTS, type Effort, MODELS, type Model, type Status } from "@/api";
import { Row } from "@/components/settings/card";

// What each model is, as its select and the line under its name say it.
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

const MODEL_OPTIONS = MODELS.map((model) => ({ value: model, label: MODEL_LOOKS[model].label }));
const EFFORT_OPTIONS = EFFORTS.map((effort) => ({ value: effort, label: EFFORT_LABELS[effort] }));

// Which model the AI engine answers with and how hard it thinks, each a row of the AI engine's
// group with its select on the right, Sonnet 5.5 and High until the user picks others. Applies to
// the suggestions written and the agent's answers from then on, as one under way finishes as it
// started.
//
//   ├──────────────────────────────────────────────────────────────┤
//   │ Model                                        (Sonnet 5.5 ▾)  │
//   │ Fast and able: the default.                                   │
//   ├──────────────────────────────────────────────────────────────┤
//   │ Thinking                                           (High ▾)  │
//   │ More thinking writes better suggestions, …                    │
export function EngineChoice({ status, onChanged }: { status: Status; onChanged: () => void }) {
	async function pickModel(picked: string) {
		const model = MODELS.find((each) => each === picked);
		if (model === undefined) return;
		if (await attempt(() => api.setModel(model))) onChanged();
	}
	async function pickEffort(picked: string) {
		const effort = EFFORTS.find((each) => each === picked);
		if (effort === undefined) return;
		if (await attempt(() => api.setEffort(effort))) onChanged();
	}
	return (
		<>
			<Row label="Model" help={MODEL_LOOKS[status.model].help}>
				<Menu
					aria-label="Model"
					value={status.model}
					options={MODEL_OPTIONS}
					onChange={pickModel}
				/>
			</Row>
			<Row
				label="Thinking"
				help="More thinking writes better suggestions, slower and heavier on your plan."
			>
				<Menu
					aria-label="Thinking"
					value={status.effort}
					options={EFFORT_OPTIONS}
					onChange={pickEffort}
				/>
			</Row>
		</>
	);
}
