import { Menu } from "@xsocial/ui";

import { api, EFFORTS, type Effort, MODELS, type Model, type Status } from "@/api";
import { Row } from "@/components/settings/card";
import { useSaved } from "@/hooks/optimistic/saved";

/** How a model shows: in its select, and in the line under the Model row's name. */
type Look = {
	/** Its name in the select: "Sonnet 5.5". */
	label: string;
	/** The line under the row's name while it is picked: "Fast and able: the default." */
	help: string;
};

/** What each model is, as its select and the line under its name say it. */
const LOOK_BY_MODEL: Record<Model, Look> = {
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

/** Each thinking level's name in its select: xhigh → "Extra high". */
const LABEL_BY_EFFORT: Record<Effort, string> = {
	low: "Low",
	medium: "Medium",
	high: "High",
	xhigh: "Extra high",
	max: "Max",
};

/** The Model select's options, in the order the app lists the models. */
const MODEL_OPTIONS = MODELS.map((model) => ({ value: model, label: LOOK_BY_MODEL[model].label }));

/** The Thinking select's options, from the lightest to the heaviest. */
const EFFORT_OPTIONS = EFFORTS.map((effort) => ({ value: effort, label: LABEL_BY_EFFORT[effort] }));

/**
 * Which model the AI engine answers with and how hard it thinks, each a row of the AI engine's
 * group with its select on the right, Sonnet 5.5 and High until the user picks others. Applies to
 * the suggestions written and the agent's answers from then on, as one under way finishes as it
 * started. Each pick is optimistic (saved.ts): the select, and the model's line, show it at once.
 *
 *   ├──────────────────────────────────────────────────────────────┤
 *   │ Model                                        (Sonnet 5.5 ▾)  │
 *   │ Fast and able: the default.                                   │
 *   ├──────────────────────────────────────────────────────────────┤
 *   │ Thinking                                           (High ▾)  │
 *   │ More thinking writes better suggestions, …                    │
 */
export function EngineChoice({
	status,
	onChanged,
}: {
	status: Status;
	/** Loads the status again, settling once it has. */
	onChanged: () => Promise<void>;
}) {
	const [model, changeModel] = useSaved({
		saved: status.model,
		save: api.setModel,
		reload: onChanged,
	});
	const [effort, changeEffort] = useSaved({
		saved: status.effort,
		save: api.setEffort,
		reload: onChanged,
	});

	/** Saves the model picked, as one of the models; the select offers no other. */
	function pickModel(picked: string) {
		const found = MODELS.find((each) => each === picked);
		if (found !== undefined) changeModel(found);
	}

	/** Saves the thinking level picked, as one of the levels; the select offers no other. */
	function pickEffort(picked: string) {
		const found = EFFORTS.find((each) => each === picked);
		if (found !== undefined) changeEffort(found);
	}

	return (
		<>
			<Row label="Model" help={LOOK_BY_MODEL[model].help}>
				<Menu aria-label="Model" value={model} options={MODEL_OPTIONS} onChange={pickModel} />
			</Row>
			<Row
				label="Thinking"
				help="More thinking writes better suggestions, slower and heavier on your plan."
			>
				<Menu aria-label="Thinking" value={effort} options={EFFORT_OPTIONS} onChange={pickEffort} />
			</Row>
		</>
	);
}
