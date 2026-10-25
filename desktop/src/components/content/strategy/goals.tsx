import type { ChannelNote, Goal } from "@xsocial/common";
import {
	Add,
	Field,
	Item,
	NoneYet,
	RequiredText,
	Rows,
	Section,
	Text,
} from "@/components/content/strategy/fields";
import { removed, replaced } from "@/components/content/strategy/form";

// What posting is for, and how each channel is posted on (docs/strategy.md, §4.6): up to 5 goals,
// each with its measure, which Insights will read; up to 10 channel notes, each a channel (its
// Publora id or its platform), how often, and how.
//
//   Goals and channels
//   ┌ demo requests from LinkedIn · 40 a quarter                               × ┐
//   ┌ linkedin-Tz9W5i6ZYG · 3 a week · Documents do best.                      × ┐
export function GoalsCard({
	goals,
	channels,
	onGoals,
	onChannels,
}: {
	goals: readonly Goal[];
	channels: readonly ChannelNote[];
	onGoals: (goals: Goal[]) => void;
	onChannels: (channels: ChannelNote[]) => void;
}) {
	return (
		<Section
			title="Goals and channels"
			help="What posting is for, and how often and how on each channel."
		>
			<Field name="Goals">
				<NoneYet items={goals} />
				<Rows
					items={goals}
					row={(goal, at) => (
						<GoalItem
							goal={goal}
							onChange={(changed) => onGoals(replaced(goals, at, changed))}
							onRemove={() => onGoals(removed(goals, at))}
						/>
					)}
				/>
				<Add
					label="Add a goal"
					room={goals.length < 5}
					onAdd={() => onGoals([...goals, { what: "", measure: null }])}
				/>
			</Field>
			<Field name="Channels">
				<NoneYet items={channels} />
				<Rows
					items={channels}
					row={(note, at) => (
						<ChannelItem
							note={note}
							onChange={(changed) => onChannels(replaced(channels, at, changed))}
							onRemove={() => onChannels(removed(channels, at))}
						/>
					)}
				/>
				<Add
					label="Add a channel"
					room={channels.length < 10}
					onAdd={() => onChannels([...channels, { channel: "", cadence: null, notes: null }])}
				/>
			</Field>
		</Section>
	);
}

function GoalItem({
	goal,
	onChange,
	onRemove,
}: {
	goal: Goal;
	onChange: (goal: Goal) => void;
	onRemove: () => void;
}) {
	return (
		<Item label={`the goal ${goal.what}`} onRemove={onRemove}>
			<div className="grid grid-cols-[1fr_12rem] gap-2">
				<RequiredText
					value={goal.what}
					onChange={(what) => onChange({ ...goal, what })}
					label="What posting is for"
					placeholder="demo requests from LinkedIn"
				/>
				<Text
					value={goal.measure}
					onChange={(measure) => onChange({ ...goal, measure })}
					label="Its measure"
					placeholder="40 a quarter"
				/>
			</div>
		</Item>
	);
}

function ChannelItem({
	note,
	onChange,
	onRemove,
}: {
	note: ChannelNote;
	onChange: (note: ChannelNote) => void;
	onRemove: () => void;
}) {
	return (
		<Item label={`the channel ${note.channel}`} onRemove={onRemove}>
			<div className="grid grid-cols-[1fr_10rem] gap-2">
				<RequiredText
					value={note.channel}
					onChange={(channel) => onChange({ ...note, channel })}
					label="The channel"
					placeholder="linkedin, or a channel's id"
				/>
				<Text
					value={note.cadence}
					onChange={(cadence) => onChange({ ...note, cadence })}
					label="How often"
					placeholder="3 a week"
				/>
			</div>
			<Text
				value={note.notes}
				onChange={(notes) => onChange({ ...note, notes })}
				label="How"
				placeholder="Documents do best."
			/>
		</Item>
	);
}
