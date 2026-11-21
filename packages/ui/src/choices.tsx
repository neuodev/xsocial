import type { Choice as ChoiceData } from "@xsocial/common";
import { cva } from "class-variance-authority";

import { CopyButton } from "@/copy";

/**
 * Claude's three choices as one radio group, quiet rows, Linear-style: the selected one is
 * loaded into the editor below, and each copies in one click. The desktop window's composer and
 * the extension's card alike.
 */
export function Choices({
	group,
	choices,
	selected,
	onSelect,
}: {
	/** Names the radio group, so each proposal's choices are their own group: its id. */
	group: string;
	choices: ChoiceData[];
	selected: ChoiceData;
	onSelect: (choice: ChoiceData) => void;
}) {
	return (
		<fieldset className="flex flex-col gap-0.5">
			<legend className="sr-only">Suggested choices</legend>
			{choices.map((choice) => (
				<Row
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

/**
 * A row's wash: the faintest grey on the selected one, on the others only on hover; Claude's
 * pick outlined in the accent blue, taking no room of its own.
 */
const row = cva("flex items-start gap-1 rounded-sm transition-colors", {
	variants: {
		selected: { true: "bg-hairline-soft", false: "hover:bg-hairline-soft" },
		pick: { true: "outline-1 -outline-offset-1 outline-link", false: "" },
	},
});

/** A choice's words: in ink when selected, else in body grey. */
const words = cva("block text-body-md", {
	variants: { selected: { true: "text-ink", false: "text-body" } },
});

/**
 * A choice as a quiet row: a small radio, its text, and Claude's reason under it once selected;
 * then its copy button, beside the label rather than in it, so copying never selects it (and a
 * label holds no button). Claude's pick is the outlined row, said aloud to screen readers.
 *
 *  ┌──────────────────────────────────────────────────────────────┐
 *  │(•) Does this apply to recruiters too ya Nervana? A first…  [⧉]│  ← Claude's pick
 *  │    A question linking the quote to her recruiting work.       │
 *  └──────────────────────────────────────────────────────────────┘
 *   ( ) Well said ya Nervana. Sometimes it's just one sentence…  [⧉]
 */
function Row({ group, choice, selected, onSelect }: ChoiceProps) {
	return (
		<div className={row({ selected, pick: choice.pick })}>
			<label className="flex min-w-0 flex-1 cursor-pointer items-start gap-2.5 py-1.5 ps-2">
				<input
					type="radio"
					name={group}
					checked={selected}
					onChange={() => onSelect(choice)}
					className="mt-1 size-3.5 shrink-0 accent-primary"
				/>
				<span className="flex min-w-0 flex-1 flex-col gap-0.5">
					<span dir="auto" className={words({ selected })}>
						{choice.text}
					</span>
					<RowReason choice={choice} selected={selected} />
				</span>
				<PickTag pick={choice.pick} />
			</label>
			<span className="shrink-0 py-0.5 pe-1">
				<CopyButton text={choice.text} />
			</span>
		</div>
	);
}

/** Claude's reason for a choice, under it in grey, once it is the one selected. */
function RowReason({ choice, selected }: { choice: ChoiceData; selected: boolean }) {
	if (!selected) return null;
	return (
		<span dir="auto" className="block text-body-sm text-mute">
			{choice.reason}
		</span>
	);
}

/** Claude's pick, said to screen readers; the outline shows it to everyone else. */
function PickTag({ pick }: { pick: boolean }) {
	if (!pick) return null;
	return <span className="sr-only">Claude's pick</span>;
}

/**
 * Claude's choices to read, not pick: on a proposal already decided, such as a declined one, so
 * what was turned down can still be seen.
 */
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

/**
 * What Claude wrote, then its one-line reason, after a "MY PICK" badge on its pick. Each line
 * takes the card's full width and lays itself out by its own language (`dir="auto"`): an Arabic
 * comment flush right, its English reason flush left. Without the full width, the text would be
 * only as wide as its longest line and an Arabic comment would sit in the middle of the card.
 */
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

/** "MY PICK", a badge before the reason of Claude's pick. */
function Pick({ pick }: { pick: boolean }) {
	if (!pick) return null;
	return (
		<span className="shrink-0 rounded-full bg-link-soft px-2 font-mono text-eyebrow text-link-deep uppercase">
			My pick
		</span>
	);
}
