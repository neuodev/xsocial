import type { Aim, Fact, MemberStrategy, Pick, Pillar } from "@xsocial/common";
import {
	Add,
	Choices,
	Field,
	Item,
	NoneYet,
	RequiredText,
	Rows,
	Section,
	Text,
	Whole,
	Words,
} from "@/components/content/strategy/fields";
import { removed, replaced, toggled } from "@/components/content/strategy/form";
import { Pillars } from "@/components/content/strategy/pillars";

// A member's own strategy's cards that the org's has none of (docs/strategy.md, §5): who they
// are, what they post about, and their instructions. Their voice, words and examples share the
// org's cards.

// Who the member is: their role, what they know best, why they post, and the facts about them a
// writer may state, each with where it comes from in their knowledge.
//
//   About you
//   Role       Head of Payroll Compliance
//   Expertise  (Egyptian labour law ×) (social insurance ×)
//   Why        [To be known for what I know] (To hire) (To sell) (Community)
//   Facts      ┌ 12 years at PwC Cairo · files/cv.pdf                          × ┐
export function AboutCard({
	strategy,
	onChange,
}: {
	strategy: MemberStrategy;
	onChange: (strategy: MemberStrategy) => void;
}) {
	const { facts } = strategy;
	return (
		<Section title="About you" help="Who you are, and what a writer may say of you.">
			<Field name="Role">
				<Text
					value={strategy.role}
					onChange={(role) => onChange({ ...strategy, role })}
					label="Your role"
					placeholder="Head of Payroll Compliance"
				/>
			</Field>
			<Field name="What you know best">
				<Words
					values={strategy.expertise}
					onChange={(expertise) => onChange({ ...strategy, expertise })}
					label="Something you know best"
					placeholder="Add an area…"
				/>
			</Field>
			<Field name="Why you post">
				<Choices
					label="Why you post"
					options={AIM_OPTIONS}
					values={strategy.goals}
					onToggle={(aim) => onChange({ ...strategy, goals: toggled(strategy.goals, aim) })}
				/>
			</Field>
			<Field
				name="Facts about you"
				help="What may be said of you, besides your material: “12 years at PwC Cairo”."
			>
				<NoneYet items={facts} />
				<Rows
					items={facts}
					row={(fact, at) => (
						<FactItem
							fact={fact}
							onChange={(changed) => onChange({ ...strategy, facts: replaced(facts, at, changed) })}
							onRemove={() => onChange({ ...strategy, facts: removed(facts, at) })}
						/>
					)}
				/>
				<Add
					label="Add a fact"
					room={facts.length < 20}
					onAdd={() => onChange({ ...strategy, facts: [...facts, { text: "", source: null }] })}
				/>
			</Field>
		</Section>
	);
}

const AIM_OPTIONS: { value: Aim; label: string }[] = [
	{ value: "thought-leadership", label: "To be known for what I know" },
	{ value: "hiring", label: "To hire" },
	{ value: "sales", label: "To sell" },
	{ value: "community", label: "Community" },
];

function FactItem({
	fact,
	onChange,
	onRemove,
}: {
	fact: Fact;
	onChange: (fact: Fact) => void;
	onRemove: () => void;
}) {
	return (
		<Item label="this fact" onRemove={onRemove}>
			<div className="grid grid-cols-[1fr_12rem] gap-2">
				<RequiredText
					value={fact.text}
					onChange={(text) => onChange({ ...fact, text })}
					label="The fact"
					placeholder="12 years at PwC Cairo"
				/>
				<Text
					value={fact.source}
					onChange={(source) => onChange({ ...fact, source })}
					label="Where it comes from"
					placeholder="files/cv.pdf"
				/>
			</div>
		</Item>
	);
}

// What the member posts about: the org's pillars they speak to, each with their share of their
// posts, and up to 3 of their own. With neither, their posts are on the org's pillars.
//
//   What you post about
//   The org's   [Payroll without fear  70 %]  (Small teams, run well)
//   Your own    ┌ Running payroll with twins at home · 30 %                     × ┐
export function PicksCard({
	strategy,
	onChange,
	orgPillars,
}: {
	strategy: MemberStrategy;
	onChange: (strategy: MemberStrategy) => void;
	orgPillars: readonly Pillar[];
}) {
	return (
		<Section
			title="What you post about"
			help="The org's pillars you speak to, and your own; with none, your posts are on the org's. Shares add up to 100% once all are given."
		>
			<OrgPicks strategy={strategy} onChange={onChange} orgPillars={orgPillars} />
			<Field name="Your own">
				<Pillars
					pillars={strategy.pillars}
					onChange={(pillars) => onChange({ ...strategy, pillars })}
					audiences={[]}
					most={3}
				/>
			</Field>
		</Section>
	);
}

// The org's pillars, each picked or not, and a share for each picked; nothing before the org
// has pillars.
function OrgPicks({
	strategy,
	onChange,
	orgPillars,
}: {
	strategy: MemberStrategy;
	onChange: (strategy: MemberStrategy) => void;
	orgPillars: readonly Pillar[];
}) {
	if (orgPillars.length === 0) return null;
	const options = orgPillars.map((pillar) => ({ value: pillar.id, label: pillar.name }));
	const picked = strategy.orgPillars.map((pick) => pick.id);
	return (
		<Field name="The org's">
			<Choices
				label="The org's pillars you speak to"
				options={options}
				values={picked}
				onToggle={(id) =>
					onChange({ ...strategy, orgPillars: picksToggled(strategy.orgPillars, id) })
				}
			/>
			<Rows
				items={strategy.orgPillars}
				row={(pick, at) => (
					<PickShare
						pick={pick}
						name={nameOf(orgPillars, pick.id)}
						onChange={(changed) =>
							onChange({ ...strategy, orgPillars: replaced(strategy.orgPillars, at, changed) })
						}
					/>
				)}
			/>
		</Field>
	);
}

// The picks with `id` taken off when picked, put on (with no share yet) when not.
function picksToggled(picks: readonly Pick[], id: string): Pick[] {
	if (picks.some((pick) => pick.id === id)) return picks.filter((pick) => pick.id !== id);
	return [...picks, { id, share: null }];
}

// A pillar's name by its id; "A pillar the org removed" for one it no longer has.
function nameOf(pillars: readonly Pillar[], id: string): string {
	const found = pillars.find((pillar) => pillar.id === id);
	if (found === undefined) return "A pillar the org removed";
	return found.name;
}

function PickShare({
	pick,
	name,
	onChange,
}: {
	pick: Pick;
	name: string;
	onChange: (pick: Pick) => void;
}) {
	return (
		<div className="flex items-center justify-between gap-3">
			<span className="text-body-md text-ink">{name}</span>
			<Whole
				value={pick.share}
				onChange={(share) => onChange({ ...pick, share })}
				label={`Your share of posts on ${name}`}
				unit="% of posts"
				min={0}
				max={100}
			/>
		</div>
	);
}

// The member's instructions: anything else, in their words, followed within the strategy.
export function InstructionsCard({
	strategy,
	onChange,
}: {
	strategy: MemberStrategy;
	onChange: (strategy: MemberStrategy) => void;
}) {
	return (
		<Section
			title="Anything else"
			help="In your own words, followed in everything written for you, within the org's strategy."
		>
			<Text
				value={strategy.instructions}
				onChange={(instructions) => onChange({ ...strategy, instructions })}
				label="Your instructions"
				placeholder="Write the way I talk: warm, direct, no corporate words. In Arabic, use Egyptian dialect."
				lines="many"
			/>
		</Section>
	);
}
