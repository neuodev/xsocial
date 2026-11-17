import type { Choice as ChoiceData } from "@xsocial/common";
import { cva } from "class-variance-authority";

import { CopyButton } from "@/copy";

/**
 * Claude's three choices as one radio group, quiet rows, Linear-style: the selected one is
 * loaded into the editor below. The desktop window's composer and the extension's card alike.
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
 * A row's wash: the selected row takes the faintest grey, the others only on hover. Its copy
 * button sits at its end, beside the label rather than in it, so copying never selects it.
 */
const row = cva("flex items-start gap-1 rounded-sm px-2 py-1.5 transition-colors", {
	variants: { selected: { true: "bg-hairline-soft", false: "hover:bg-hairline-soft" } },
});

/** A choice's text: in ink when selected, else in body grey. */
const rowText = cva("block text-body-md", {
	variants: { selected: { true: "text-ink", false: "text-body" } },
});

/**
 * A choice as a quiet row: a small radio, its text, "PICK" at the end of Claude's pick, Claude's
 * reason under it once selected, and a button copying the choice's own text.
 *
 *   (•) Does this apply to recruiters too ya Nervana? A first…   PICK  ⧉
 *       A question linking the quote to her recruiting work.
 *   ( ) Well said ya Nervana. Sometimes it's just one sentence…        ⧉
 */
function Row({ group, choice, selected, onSelect }: ChoiceProps) {
	return (
		<div className={row({ selected })}>
			<label className="flex min-w-0 flex-1 cursor-pointer items-start gap-2.5">
				<input
					type="radio"
					name={group}
					checked={selected}
					onChange={() => onSelect(choice)}
					className="mt-1 size-3.5 shrink-0 accent-primary"
				/>
				<span className="flex min-w-0 flex-1 flex-col gap-0.5">
					<span dir="auto" className={rowText({ selected })}>
						{choice.text}
					</span>
					<RowReason choice={choice} selected={selected} />
				</span>
				<PickTag pick={choice.pick} />
			</label>
			<CopyButton text={choice.text} />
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

/** "PICK", small, at the end of Claude's pick: the accent blue marks what it suggests. */
function PickTag({ pick }: { pick: boolean }) {
	if (!pick) return null;
	return <span className="mt-0.5 shrink-0 font-mono text-eyebrow text-link uppercase">Pick</span>;
}

/**
 * Claude's choices to read, not pick: on a proposal already decided, such as a declined one, so
 * what was turned down can still be seen, and copied.
 */
export function ChoiceList({ choices }: { choices: ChoiceData[] }) {
	return (
		<ul className="flex flex-col gap-2">
			{choices.map((choice) => (
				<ListItem key={choice.id} choice={choice} />
			))}
		</ul>
	);
}

/** One of Claude's choices to read, and a button at its end copying its text. */
function ListItem({ choice }: { choice: ChoiceData }) {
	return (
		<li className="flex items-start gap-2 rounded-sm border border-hairline p-3">
			<ChoiceText choice={choice} />
			<CopyButton text={choice.text} />
		</li>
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

/** "MY PICK", a small badge before the reason of Claude's pick. */
function Pick({ pick }: { pick: boolean }) {
	if (!pick) return null;
	return (
		<span className="shrink-0 rounded-full bg-link-soft px-2 font-mono text-eyebrow text-link-deep uppercase">
			My pick
		</span>
	);
}
