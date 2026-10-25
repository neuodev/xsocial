import type { Audience, Positioning } from "@xsocial/common";
import {
	Add,
	Field,
	Item,
	NoneYet,
	RequiredText,
	Rows,
	Section,
	Text,
	Words,
} from "@/components/content/strategy/fields";
import { newId, removed, replaced } from "@/components/content/strategy/form";

type Alternative = Positioning["alternatives"][number];
type Differentiator = Positioning["differentiators"][number];

// Where the org stands (docs/strategy.md, §4.1, after April Dunford's positioning): what it is in
// one line and the market it is in, what customers would use instead, what only it does.
//
//   Positioning
//   One-liner        Payroll for teams of 5–200 in Egypt and the Gulf, run in an afternoon.
//   Category         payroll software
//   Alternatives     ┌ spreadsheets · free, until the first fine                 × ┐
//   Only you         ┌ files social insurance itself · no month-end trip         × ┐
export function PositioningCard({
	positioning,
	onChange,
}: {
	positioning: Positioning;
	onChange: (positioning: Positioning) => void;
}) {
	const { alternatives, differentiators } = positioning;
	return (
		<Section
			title="Positioning"
			help="Who it's for, what they'd use instead, and what only you do: the ground every post stands on."
		>
			<Field name="One-liner">
				<Text
					value={positioning.oneLiner}
					onChange={(oneLiner) => onChange({ ...positioning, oneLiner })}
					label="What it does, for whom, in one line"
					placeholder="Payroll for teams of 5–200 in Egypt and the Gulf, run in an afternoon."
				/>
			</Field>
			<Field name="Category" help="The market it is in, as its buyers would name it.">
				<Text
					value={positioning.category}
					onChange={(category) => onChange({ ...positioning, category })}
					label="Its category"
					placeholder="payroll software"
				/>
			</Field>
			<Field name="What customers use instead">
				<NoneYet items={alternatives} />
				<Rows
					items={alternatives}
					row={(each, at) => (
						<AlternativeItem
							item={each}
							onChange={(changed) =>
								onChange({ ...positioning, alternatives: replaced(alternatives, at, changed) })
							}
							onRemove={() => onChange({ ...positioning, alternatives: removed(alternatives, at) })}
						/>
					)}
				/>
				<Add
					label="Add an alternative"
					room={alternatives.length < 8}
					onAdd={() =>
						onChange({ ...positioning, alternatives: [...alternatives, { name: "", why: null }] })
					}
				/>
			</Field>
			<Field name="What only you do" help="And what that gives customers.">
				<NoneYet items={differentiators} />
				<Rows
					items={differentiators}
					row={(each, at) => (
						<DifferentiatorItem
							item={each}
							onChange={(changed) =>
								onChange({
									...positioning,
									differentiators: replaced(differentiators, at, changed),
								})
							}
							onRemove={() =>
								onChange({ ...positioning, differentiators: removed(differentiators, at) })
							}
						/>
					)}
				/>
				<Add
					label="Add one"
					room={differentiators.length < 6}
					onAdd={() =>
						onChange({
							...positioning,
							differentiators: [...differentiators, { attribute: "", value: "" }],
						})
					}
				/>
			</Field>
		</Section>
	);
}

function AlternativeItem({
	item,
	onChange,
	onRemove,
}: {
	item: Alternative;
	onChange: (item: Alternative) => void;
	onRemove: () => void;
}) {
	return (
		<Item label={`the alternative ${item.name}`} onRemove={onRemove}>
			<div className="grid grid-cols-2 gap-2">
				<RequiredText
					value={item.name}
					onChange={(name) => onChange({ ...item, name })}
					label="The alternative"
					placeholder="spreadsheets"
				/>
				<Text
					value={item.why}
					onChange={(why) => onChange({ ...item, why })}
					label="Why customers use it"
					placeholder="free, until the first fine"
				/>
			</div>
		</Item>
	);
}

function DifferentiatorItem({
	item,
	onChange,
	onRemove,
}: {
	item: Differentiator;
	onChange: (item: Differentiator) => void;
	onRemove: () => void;
}) {
	return (
		<Item label={`"${item.attribute}"`} onRemove={onRemove}>
			<RequiredText
				value={item.attribute}
				onChange={(attribute) => onChange({ ...item, attribute })}
				label="What only you do"
				placeholder="files social insurance itself"
			/>
			<RequiredText
				value={item.value}
				onChange={(value) => onChange({ ...item, value })}
				label="What it gives customers"
				placeholder="no month-end trip to the office"
			/>
		</Item>
	);
}

// Who reads the org (docs/strategy.md, §4.1): up to 4 audiences, each with its roles, goals,
// pains and objections; the first added is the one written for first.
//
//   Audiences
//   ┌ Founder-CEO of a 20-person startup                                       × ┐
//   │ Roles (CEO ×)  What they want (payroll off their plate ×)  …               │
//   └────────────────────────────────────────────────────────────────────────────┘
export function AudiencesCard({
	audiences,
	onChange,
}: {
	audiences: readonly Audience[];
	onChange: (audiences: Audience[]) => void;
}) {
	return (
		<Section
			title="Audiences"
			help="Who reads you: their role, what they want, what hurts, what holds them back."
		>
			<NoneYet items={audiences} />
			{audiences.map((audience, at) => (
				<AudienceItem
					key={audience.id}
					audience={audience}
					onChange={(changed) => onChange(replaced(audiences, at, changed))}
					onRemove={() => onChange(removed(audiences, at))}
				/>
			))}
			<Add
				label="Add an audience"
				room={audiences.length < 4}
				onAdd={() => onChange([...audiences, newAudience(audiences.length === 0)])}
			/>
		</Section>
	);
}

// A new audience, named as it is added; the first written for when it is the first.
function newAudience(primary: boolean): Audience {
	return { id: newId(), name: "", roles: [], goals: [], pains: [], objections: [], primary };
}

// An audience's lists of words, each under its name.
type AudienceList = "roles" | "goals" | "pains" | "objections";

const AUDIENCE_LISTS: { key: AudienceList; name: string; placeholder: string }[] = [
	{ key: "roles", name: "Roles", placeholder: "Add a role…" },
	{ key: "goals", name: "What they want", placeholder: "Add a goal…" },
	{ key: "pains", name: "What hurts", placeholder: "Add a pain…" },
	{ key: "objections", name: "What holds them back", placeholder: "Add an objection…" },
];

function AudienceItem({
	audience,
	onChange,
	onRemove,
}: {
	audience: Audience;
	onChange: (audience: Audience) => void;
	onRemove: () => void;
}) {
	return (
		<Item label={`the audience ${audience.name}`} onRemove={onRemove}>
			<RequiredText
				value={audience.name}
				onChange={(name) => onChange({ ...audience, name })}
				label="Who they are"
				placeholder="Founder-CEO of a 20-person startup"
			/>
			{AUDIENCE_LISTS.map((list) => (
				<AudienceWords
					key={list.key}
					name={list.name}
					placeholder={list.placeholder}
					values={audience[list.key]}
					onChange={(values) => onChange({ ...audience, [list.key]: values })}
				/>
			))}
		</Item>
	);
}

function AudienceWords({
	name,
	placeholder,
	values,
	onChange,
}: {
	name: string;
	placeholder: string;
	values: readonly string[];
	onChange: (values: string[]) => void;
}) {
	return (
		<Field name={name}>
			<Words values={values} onChange={onChange} label={name} placeholder={placeholder} />
		</Field>
	);
}
