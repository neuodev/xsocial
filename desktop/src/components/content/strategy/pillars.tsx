import type { Audience, Format, Pillar, Purpose } from "@xsocial/common";

import {
	Add,
	Choice,
	Choices,
	Field,
	Item,
	NoneYet,
	RequiredText,
	Text,
	Whole,
	Words,
} from "@/components/content/strategy/fields";
import { newPillar, removed, replaced, toggled } from "@/components/content/strategy/form";

// Pillars (docs/strategy.md, §4.3): the themes posted about, each for some of the org's
// audiences and a purpose, with a target share of posts; the shares given add up to 100 at most,
// and to 100 exactly once each has one. The org's up to 5, a member's own up to 3 (`most`).
//
//   ┌ Payroll without fear                                                    × ┐
//   │ The rules, deadlines and fines, made plain.                                │
//   │ For (Founders)   To build [Trust]   40 % of posts                          │
//   │ Topics (social insurance changes in 2027 ×)   Formats [Text] [Document]    │
//   └────────────────────────────────────────────────────────────────────────────┘
//   + Add a pillar
export function Pillars({
	pillars,
	onChange,
	audiences,
	most,
}: {
	pillars: readonly Pillar[];
	onChange: (pillars: Pillar[]) => void;
	audiences: readonly Audience[];
	most: number;
}) {
	return (
		<div className="flex flex-col gap-2">
			<NoneYet items={pillars} />
			{pillars.map((pillar, at) => (
				<PillarItem
					key={pillar.id}
					pillar={pillar}
					audiences={audiences}
					onChange={(changed) => onChange(replaced(pillars, at, changed))}
					onRemove={() => onChange(removed(pillars, at))}
				/>
			))}
			<Add
				label="Add a pillar"
				room={pillars.length < most}
				onAdd={() => onChange([...pillars, newPillar()])}
			/>
		</div>
	);
}

const PURPOSE_OPTIONS: { value: Purpose; label: string }[] = [
	{ value: "awareness", label: "Awareness" },
	{ value: "trust", label: "Trust" },
	{ value: "demand", label: "Demand" },
	{ value: "hiring", label: "Hiring" },
	{ value: "community", label: "Community" },
];

const FORMAT_OPTIONS: { value: Format; label: string }[] = [
	{ value: "text", label: "Text" },
	{ value: "image", label: "Image" },
	{ value: "video", label: "Video" },
	{ value: "document", label: "Document" },
];

function PillarItem({
	pillar,
	audiences,
	onChange,
	onRemove,
}: {
	pillar: Pillar;
	audiences: readonly Audience[];
	onChange: (pillar: Pillar) => void;
	onRemove: () => void;
}) {
	return (
		<Item label={`the pillar ${pillar.name}`} onRemove={onRemove}>
			<RequiredText
				value={pillar.name}
				onChange={(name) => onChange({ ...pillar, name })}
				label="Its name"
				placeholder="Payroll without fear"
			/>
			<Text
				value={pillar.about}
				onChange={(about) => onChange({ ...pillar, about })}
				label="What it is about"
				placeholder="The rules, deadlines and fines, made plain."
				lines="many"
			/>
			<PillarAudiences pillar={pillar} audiences={audiences} onChange={onChange} />
			<Field name="Purpose">
				<Choice
					label="Its purpose"
					options={PURPOSE_OPTIONS}
					value={pillar.goal}
					onChange={(goal) => onChange({ ...pillar, goal })}
				/>
			</Field>
			<Field name="Share of posts">
				<Whole
					value={pillar.share}
					onChange={(share) => onChange({ ...pillar, share })}
					label="Its share of posts"
					unit="% of posts"
					min={0}
					max={100}
				/>
			</Field>
			<Field name="Topics">
				<Words
					values={pillar.topics}
					onChange={(topics) => onChange({ ...pillar, topics })}
					label="A topic"
					placeholder="Add a topic…"
				/>
			</Field>
			<Field name="Formats">
				<Choices
					label="Its formats"
					options={FORMAT_OPTIONS}
					values={pillar.formats}
					onToggle={(format) => onChange({ ...pillar, formats: toggled(pillar.formats, format) })}
				/>
			</Field>
		</Item>
	);
}

// The org's audiences a pillar is for, picked from those it names; nothing before it names any.
function PillarAudiences({
	pillar,
	audiences,
	onChange,
}: {
	pillar: Pillar;
	audiences: readonly Audience[];
	onChange: (pillar: Pillar) => void;
}) {
	if (audiences.length === 0) return null;
	const options = audiences.map((audience) => ({ value: audience.id, label: audience.name }));
	return (
		<Field name="For">
			<Choices
				label="The audiences it is for"
				options={options}
				values={pillar.audienceIds}
				onToggle={(id) => onChange({ ...pillar, audienceIds: toggled(pillar.audienceIds, id) })}
			/>
		</Field>
	);
}
