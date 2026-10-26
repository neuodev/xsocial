import type { Choice as ChoiceData } from "@xsocial/common";

// Claude's three choices as one radio group: the selected one is loaded into the editor below.
// Each shows its text, Claude's one-line reason for it and, on Claude's pick, a "MY PICK" badge.
// The desktop window's composer and the extension's card alike.
export function Choices({
	group,
	choices,
	selected,
	onSelect,
}: {
	// Names the radio group, so each proposal's choices are their own group: its id.
	group: string;
	choices: ChoiceData[];
	selected: ChoiceData;
	onSelect: (choice: ChoiceData) => void;
}) {
	return (
		<fieldset className="flex flex-col gap-2">
			<legend className="sr-only">Suggested choices</legend>
			{choices.map((choice) => (
				<Choice
					key={choice.id}
					group={group}
					choice={choice}
					selected={choice.id === selected.id}
					onSelect={onSelect}
				/>
			))}
		</fieldset>
	);
}

// A selected choice takes the ink border, the others the hairline, as DESIGN.md's inputs do.
function Choice({
	group,
	choice,
	selected,
	onSelect,
}: {
	group: string;
	choice: ChoiceData;
	selected: boolean;
	onSelect: (choice: ChoiceData) => void;
}) {
	const border = selected ? "border-ink" : "border-hairline hover:bg-hairline-soft";
	return (
		<label
			className={`flex cursor-pointer gap-3 rounded-sm border p-3 transition-colors ${border}`}
		>
			<input
				type="radio"
				name={group}
				checked={selected}
				onChange={() => onSelect(choice)}
				className="mt-1 accent-primary"
			/>
			<ChoiceText choice={choice} />
		</label>
	);
}

// Claude's choices to read, not pick: on a proposal already decided, such as a declined one, so
// what was turned down can still be seen.
export function ChoiceList({ choices }: { choices: ChoiceData[] }) {
	return (
		<ul className="flex flex-col gap-2">
			{choices.map((choice) => (
				<li key={choice.id} className="rounded-sm border border-hairline p-3">
					<ChoiceText choice={choice} />
				</li>
			))}
		</ul>
	);
}

// What Claude wrote, then its one-line reason, after a "MY PICK" badge on its pick. Each line
// takes the card's full width and lays itself out by its own language (`dir="auto"`): an Arabic
// comment flush right, its English reason flush left. Without the full width, the text would be
// only as wide as its longest line and an Arabic comment would sit in the middle of the card.
function ChoiceText({ choice }: { choice: ChoiceData }) {
	return (
		<span className="flex min-w-0 flex-1 flex-col gap-1">
			<span dir="auto" className="block text-body-md text-ink">
				{choice.text}
			</span>
			<span dir="auto" className="flex items-center gap-2 text-body-sm text-mute">
				<Pick pick={choice.pick} />
				{choice.reason}
			</span>
		</span>
	);
}

function Pick({ pick }: { pick: boolean }) {
	if (!pick) return null;
	return (
		<span className="shrink-0 rounded-full bg-link-soft px-2 font-mono text-eyebrow text-link-deep uppercase">
			My pick
		</span>
	);
}
