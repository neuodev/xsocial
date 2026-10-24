import type { Situation, Tone, Trait, Voice } from "@xsocial/common";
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
import { removed, replaced } from "@/components/content/strategy/form";

// The voice (docs/strategy.md, §4.4): the traits, each what it is and is not on a real sentence;
// the tone on four scales; how the tone shifts in a situation. The org has up to 4 traits, a
// member up to 3 (`most`); a member's parts left empty take the org's.
//
//   Voice
//   Traits      ┌ plain-spoken · not blunt · "The fine is EGP 10,000…"  × ┐
//   Tone        Serious   (Very funny) (Funny) (Neither) [Serious] (Very serious)
//   Situations  ┌ an outage · Own it first; no jokes.                    × ┐
export function VoiceCard({
	voice,
	onChange,
	most,
	help,
}: {
	voice: Voice;
	onChange: (voice: Voice) => void;
	most: number;
	help: string;
}) {
	return (
		<Section title="Voice" help={help}>
			<Field name="Traits" help="What it is, and is not, each shown on a real sentence.">
				<NoneYet items={voice.traits} />
				<Rows
					items={voice.traits}
					row={(each, at) => (
						<TraitItem
							item={each}
							onChange={(changed) =>
								onChange({ ...voice, traits: replaced(voice.traits, at, changed) })
							}
							onRemove={() => onChange({ ...voice, traits: removed(voice.traits, at) })}
						/>
					)}
				/>
				<Add
					label="Add a trait"
					room={voice.traits.length < most}
					onAdd={() =>
						onChange({
							...voice,
							traits: [...voice.traits, { is: "", isNot: null, example: null }],
						})
					}
				/>
			</Field>
			<Field
				name="Tone"
				help="Each scale from one end to the other; unset, it is left to the writer."
			>
				<ToneScales tone={voice.tone} onChange={(tone) => onChange({ ...voice, tone })} />
			</Field>
			<Field name="Situations" help="How the tone shifts: on an outage, a launch, hard news.">
				<NoneYet items={voice.situations} />
				<Rows
					items={voice.situations}
					row={(each, at) => (
						<SituationItem
							item={each}
							onChange={(changed) =>
								onChange({ ...voice, situations: replaced(voice.situations, at, changed) })
							}
							onRemove={() => onChange({ ...voice, situations: removed(voice.situations, at) })}
						/>
					)}
				/>
				<Add
					label="Add a situation"
					room={voice.situations.length < 6}
					onAdd={() =>
						onChange({ ...voice, situations: [...voice.situations, { when: "", how: "" }] })
					}
				/>
			</Field>
		</Section>
	);
}

function TraitItem({
	item,
	onChange,
	onRemove,
}: {
	item: Trait;
	onChange: (item: Trait) => void;
	onRemove: () => void;
}) {
	return (
		<Item label={`the trait ${item.is}`} onRemove={onRemove}>
			<div className="grid grid-cols-2 gap-2">
				<RequiredText
					value={item.is}
					onChange={(is) => onChange({ ...item, is })}
					label="What it is"
					placeholder="Plain-spoken"
				/>
				<Text
					value={item.isNot}
					onChange={(isNot) => onChange({ ...item, isNot })}
					label="What it is not"
					placeholder="Not blunt"
				/>
			</div>
			<Text
				value={item.example}
				onChange={(example) => onChange({ ...item, example })}
				label="An example"
				placeholder="The fine is EGP 10,000. Here's how to avoid it."
				lines="many"
			/>
		</Item>
	);
}

function SituationItem({
	item,
	onChange,
	onRemove,
}: {
	item: Situation;
	onChange: (item: Situation) => void;
	onRemove: () => void;
}) {
	return (
		<Item label={`the situation ${item.when}`} onRemove={onRemove}>
			<RequiredText
				value={item.when}
				onChange={(when) => onChange({ ...item, when })}
				label="When"
				placeholder="An outage"
			/>
			<RequiredText
				value={item.how}
				onChange={(how) => onChange({ ...item, how })}
				label="How the tone shifts"
				placeholder="Own it first; no jokes."
			/>
		</Item>
	);
}

// The four scales, each from −2 to +2 toward its first word (docs/strategy.md, §4.4).
const SCALES: { key: keyof Tone; plus: string; minus: string }[] = [
	{ key: "serious", plus: "Serious", minus: "Funny" },
	{ key: "formal", plus: "Formal", minus: "Casual" },
	{ key: "respectful", plus: "Respectful", minus: "Irreverent" },
	{ key: "matterOfFact", plus: "Matter-of-fact", minus: "Enthusiastic" },
];

function ToneScales({ tone, onChange }: { tone: Tone; onChange: (tone: Tone) => void }) {
	return (
		<div className="flex flex-col gap-2">
			{SCALES.map((scale) => (
				<ToneScale
					key={scale.key}
					plus={scale.plus}
					minus={scale.minus}
					value={tone[scale.key]}
					onChange={(value) => onChange({ ...tone, [scale.key]: value })}
				/>
			))}
		</div>
	);
}

// One scale as five chips, from very much its second word to very much its first: (Very funny)
// (Funny) (Neither) (Serious) (Very serious), held as −2 to +2.
function ToneScale({
	plus,
	minus,
	value,
	onChange,
}: {
	plus: string;
	minus: string;
	value: number | null;
	onChange: (value: number | null) => void;
}) {
	const options = [
		{ value: "-2", label: `Very ${minus.toLowerCase()}` },
		{ value: "-1", label: minus },
		{ value: "0", label: "Neither" },
		{ value: "1", label: plus },
		{ value: "2", label: `Very ${plus.toLowerCase()}` },
	];
	return (
		<div className="flex items-center gap-3">
			<span className="w-28 shrink-0 text-body-sm text-mute">
				{plus} or {minus.toLowerCase()}
			</span>
			<Choice
				label={`${plus} or ${minus.toLowerCase()}`}
				options={options}
				value={scaleText(value)}
				onChange={(chosen) => onChange(scaleValue(chosen))}
			/>
		</div>
	);
}

// A scale's value as its chip's: 1 → "1"; none → null.
function scaleText(value: number | null): string | null {
	if (value === null) return null;
	return String(value);
}

// A chip's value as the scale's: "-2" → −2; none → null.
function scaleValue(chosen: string | null): number | null {
	if (chosen === null) return null;
	return Number(chosen);
}
