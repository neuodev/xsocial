import type { Example, Pillar } from "@xsocial/common";
import {
	Add,
	Choice,
	Field,
	Item,
	NoneYet,
	RequiredText,
	Rows,
	Section,
	Text,
} from "@/components/content/strategy/fields";
import { removed, replaced, textOf } from "@/components/content/strategy/form";

// Examples (docs/strategy.md, §4.6): posts done right, and wrong, each saying why, which teach a
// writer more than any adjective; for a pillar, or for the voice. Up to 10. Typed in here; one
// picked from the refs (by its id) shows as the ref it is.
//
//   Examples
//   ┌ [Done right] (Done wrong)   For (Payroll without fear)                    × ┐
//   │ "The fine is EGP 10,000. Here's how to avoid it."                          │
//   │ Why: one fine, one fix.                                                     │
//   └────────────────────────────────────────────────────────────────────────────┘
export function ExamplesCard({
	examples,
	onChange,
	pillars,
	help,
}: {
	examples: readonly Example[];
	onChange: (examples: Example[]) => void;
	pillars: readonly Pillar[];
	help: string;
}) {
	return (
		<Section title="Examples" help={help}>
			<NoneYet items={examples} />
			<Rows
				items={examples}
				row={(example, at) => (
					<ExampleItem
						example={example}
						pillars={pillars}
						onChange={(changed) => onChange(replaced(examples, at, changed))}
						onRemove={() => onChange(removed(examples, at))}
					/>
				)}
			/>
			<Add
				label="Add an example"
				room={examples.length < 10}
				onAdd={() =>
					onChange([
						...examples,
						{ refId: null, text: "", verdict: "good", pillarId: null, why: "" },
					])
				}
			/>
		</Section>
	);
}

const VERDICT_OPTIONS: { value: Example["verdict"]; label: string }[] = [
	{ value: "good", label: "Done right" },
	{ value: "bad", label: "Done wrong" },
];

function ExampleItem({
	example,
	pillars,
	onChange,
	onRemove,
}: {
	example: Example;
	pillars: readonly Pillar[];
	onChange: (example: Example) => void;
	onRemove: () => void;
}) {
	return (
		<Item label="this example" onRemove={onRemove}>
			<Choice
				label="Done right or wrong"
				required
				options={VERDICT_OPTIONS}
				value={example.verdict}
				onChange={(verdict) => onChange({ ...example, verdict: verdictOf(verdict, example) })}
			/>
			<ExamplePillar example={example} pillars={pillars} onChange={onChange} />
			<ExampleText example={example} onChange={onChange} />
			<Field name="Why">
				<RequiredText
					value={example.why}
					onChange={(why) => onChange({ ...example, why })}
					label="Why it is an example"
					placeholder="One fine, one fix."
				/>
			</Field>
		</Item>
	);
}

// A verdict chip pressed again unsets nothing: an example is always one or the other.
function verdictOf(chosen: Example["verdict"] | null, example: Example): Example["verdict"] {
	if (chosen === null) return example.verdict;
	return chosen;
}

// The example itself: its text, typed; or the ref it was picked from, named by its id.
function ExampleText({
	example,
	onChange,
}: {
	example: Example;
	onChange: (example: Example) => void;
}) {
	if (example.refId !== null) {
		return <p className="text-body-md text-mute">The ref {example.refId}</p>;
	}
	return (
		<Text
			value={textOf(example.text)}
			onChange={(text) => onChange({ ...example, text: textOf(text) })}
			label="The post"
			placeholder="The fine is EGP 10,000. Here's how to avoid it."
			lines="many"
		/>
	);
}

// The pillar an example shows, picked from the strategy's; none for one about the voice, and
// nothing to pick before it has pillars.
function ExamplePillar({
	example,
	pillars,
	onChange,
}: {
	example: Example;
	pillars: readonly Pillar[];
	onChange: (example: Example) => void;
}) {
	if (pillars.length === 0) return null;
	const options = pillars.map((pillar) => ({ value: pillar.id, label: pillar.name }));
	return (
		<Field name="For" help="A pillar, or none for the voice.">
			<Choice
				label="The pillar it shows"
				options={options}
				value={example.pillarId}
				onChange={(pillarId) => onChange({ ...example, pillarId })}
			/>
		</Field>
	);
}
