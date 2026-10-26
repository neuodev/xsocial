import type { Choice as ChoiceData } from "@xsocial/common";

// Claude's three choices as one radio group: the selected one is loaded into the editor below.
// The desktop window's composer and the extension's card alike, by `look`:
//
// | look    | each choice                                                   | in            |
// | ------- | ------------------------------------------------------------- | ------------- |
// | `cards` | a bordered box: its text, its reason, "MY PICK" on the pick    | the window    |
// | `rows`  | a quiet row, Linear-style: its text, "PICK" at its end; the   | the extension |
// |         | reason under the selected one only                            | card          |
export function Choices({
	group,
	choices,
	selected,
	onSelect,
	look = "cards",
}: {
	// Names the radio group, so each proposal's choices are their own group: its id.
	group: string;
	choices: ChoiceData[];
	selected: ChoiceData;
	onSelect: (choice: ChoiceData) => void;
	look?: "cards" | "rows";
}) {
	const Drawn = LOOKS[look];
	return (
		<fieldset className={GAPS[look]}>
			<legend className="sr-only">Suggested choices</legend>
			{choices.map((choice) => (
				<Drawn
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

type ChoiceProps = {
	group: string;
	choice: ChoiceData;
	selected: boolean;
	onSelect: (choice: ChoiceData) => void;
};

// A choice as a quiet row: a small radio, its text (in ink when selected, else in body grey),
// "PICK" at the end of Claude's pick, and Claude's reason under it once selected. The selected
// row takes the faintest grey wash, the others only on hover.
//
//   (•) Does this apply to recruiters too ya Nervana? A first…   PICK
//       A question linking the quote to her recruiting work.
//   ( ) Well said ya Nervana. Sometimes it's just one sentence…
function Row({ group, choice, selected, onSelect }: ChoiceProps) {
	const shade = selected ? "bg-hairline-soft" : "hover:bg-hairline-soft";
	const ink = selected ? "text-ink" : "text-body";
	return (
		<label
			className={`flex cursor-pointer items-start gap-2.5 rounded-sm px-2 py-1.5 transition-colors ${shade}`}
		>
			<input
				type="radio"
				name={group}
				checked={selected}
				onChange={() => onSelect(choice)}
				className="mt-1 size-3.5 shrink-0 accent-primary"
			/>
			<span className="flex min-w-0 flex-1 flex-col gap-0.5">
				<span dir="auto" className={`block text-body-md ${ink}`}>
					{choice.text}
				</span>
				<RowReason choice={choice} selected={selected} />
			</span>
			<PickTag pick={choice.pick} />
		</label>
	);
}

// Claude's reason for a choice, under it in grey, once it is the one selected.
function RowReason({ choice, selected }: { choice: ChoiceData; selected: boolean }) {
	if (!selected) return null;
	return (
		<span dir="auto" className="block text-body-sm text-mute">
			{choice.reason}
		</span>
	);
}

// "PICK", small, at the end of Claude's pick: the accent blue marks what it suggests.
function PickTag({ pick }: { pick: boolean }) {
	if (!pick) return null;
	return <span className="mt-0.5 shrink-0 font-mono text-eyebrow text-link uppercase">Pick</span>;
}

// A choice as a bordered box: a selected one takes the ink border, the others the hairline, as
// DESIGN.md's inputs do.
function Box({ group, choice, selected, onSelect }: ChoiceProps) {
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

// What draws a choice, and the space between them, by look.
const LOOKS = { cards: Box, rows: Row };
const GAPS = { cards: "flex flex-col gap-2", rows: "flex flex-col gap-0.5" };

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
