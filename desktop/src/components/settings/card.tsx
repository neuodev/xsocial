import type { ReactNode } from "react";

/**
 * Settings, Linear's (DESIGN.md §6, §7 "Settings card"): a page is a 672px column down the
 * middle, 64px from the top, under its title (24px); a group, its heading (15px) and a line of
 * help over a card lifted a step off the page (the raised surface, a 0.5px ring, never a solid
 * border, its corners 12px); a setting, a row of that card, at least 60px tall, its name (13px)
 * over a line of help (12px, grey) on the left and its control on the right; rows parted by
 * rules inset to the text, 16px from the card's sides. What needs the card's width (a list, a
 * text to write, a table) is a block: its name and help over it.
 *
 *   Preferences
 *
 *   General
 *   ╭──────────────────────────────────────────────────────────────╮
 *   │  Default home view                          (Linear Agent ▾)  │
 *   │  Select which view to display when launching                  │
 *   │  ────────────────────────────────────────────────────────────  │
 *   │  Convert text emoticons into emojis                    [ ●]   │
 *   │  Strings like :) will be converted                            │
 *   ╰──────────────────────────────────────────────────────────────╯
 */

/** A settings page's column: its title, then its groups, 48px apart. */
export function Column({ title, children }: { title: string; children: ReactNode }) {
	return (
		<div className="mx-auto flex w-full max-w-2xl flex-col gap-12 px-6 pt-16 pb-16">
			<h1 className="text-title text-ink">{title}</h1>
			{children}
		</div>
	);
}

/**
 * A group of settings: its heading and, when it needs one, a line of help, then its rows in a
 * raised card, each row's rule inset to the text. A list's group may carry a control on its
 * heading's line, such as its filter, which takes no row of its own.
 *
 *   Accounts                                                     (≡)
 */
export function Group({
	title,
	help,
	action,
	children,
}: {
	/** The group's heading over its card: "Engine". */
	title: string;
	/** A line under the heading, when the group needs one. */
	help?: string;
	/** A control at the end of the heading's line: a list's filter button. */
	action?: ReactNode;
	/** Its rows and blocks, parted by rules inset to the text. */
	children: ReactNode;
}) {
	return (
		<section className="flex flex-col gap-4">
			<div className="flex flex-col gap-1 px-4">
				<div className="flex items-center justify-between gap-2">
					<h2 className="text-section text-ink">{title}</h2>
					{action}
				</div>
				<Help help={help} />
			</div>
			<div className="rounded-md bg-raised px-4 shadow-ring">
				<div className="flex flex-col divide-y divide-divider">{children}</div>
			</div>
		</section>
	);
}

/**
 * One setting: its name over a line of help on the left, its control on the right, at least
 * 60px tall; no control for one that can't be changed yet (a repository being added).
 *
 *   Start at login                                         [ ●]
 *   Runs in the menu bar so the 8am and 1pm runs happen.
 */
export function Row({
	label,
	help,
	children,
}: {
	/** The setting's name: "Start at login". */
	label: string;
	/** A line under the name saying what it does. */
	help?: string;
	/** Its control, on the right; none for one that can't be changed yet. */
	children?: ReactNode;
}) {
	return (
		<div className="flex min-h-15 items-center justify-between gap-6 py-3.5">
			<div className="flex min-w-0 flex-col gap-0.5">
				<p className="text-label-sm text-ink">{label}</p>
				<Help help={help} />
			</div>
			<div className="flex shrink-0 items-center gap-2">{children}</div>
		</div>
	);
}

/**
 * A setting that needs the card's width (a list, a text to write, a table): its name and help,
 * when it has them, over it.
 */
export function Block({
	label,
	help,
	children,
}: {
	/** The setting's name over it, when it has one. */
	label?: string;
	/** A line under the name, when it has one. */
	help?: string;
	/** What takes the card's width. */
	children: ReactNode;
}) {
	return (
		<div className="flex flex-col gap-3 py-4">
			<BlockHeading label={label} help={help} />
			{children}
		</div>
	);
}

/** A block's name and help over it; nothing when it has neither. */
function BlockHeading({ label, help }: { label: string | undefined; help: string | undefined }) {
	if (label === undefined && help === undefined) return null;
	return (
		<div className="flex flex-col gap-0.5">
			<Label label={label} />
			<Help help={help} />
		</div>
	);
}

/** A block's name, in ink; nothing without one. */
function Label({ label }: { label: string | undefined }) {
	if (label === undefined) return null;
	return <p className="text-label-sm text-ink">{label}</p>;
}

/** A line of help under a name, muted; nothing without one. */
function Help({ help }: { help: string | undefined }) {
	if (help === undefined) return null;
	return <p className="text-body-sm text-mute">{help}</p>;
}
