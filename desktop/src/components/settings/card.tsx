import type { ReactNode } from "react";

/**
 * Settings, Linear-style: a page is a narrow column under its title; a group, a small label
 * over a rounded hairline panel; a setting, a row of that panel, its name and a line of help on
 * the left and its control on the right, rows parted by hairlines. What needs the panel's width
 * (a list, a text to write, a table) is a block: its name and help over it.
 *
 *   AI
 *
 *   Engine
 *   ┌──────────────────────────────────────────────────────────────┐
 *   │ Model                                            (Sonnet ▾)  │
 *   │ Which Claude writes for you.                                  │
 *   ├──────────────────────────────────────────────────────────────┤
 *   │ Thinking                                           (High ▾)  │
 *   └──────────────────────────────────────────────────────────────┘
 */

/** A settings page's column: its title, then its groups, down the middle. */
export function Column({ title, children }: { title: string; children: ReactNode }) {
	return (
		<div className="mx-auto flex w-full max-w-2xl flex-col gap-8 px-6 py-10">
			<h1 className="text-heading-md text-ink">{title}</h1>
			{children}
		</div>
	);
}

/**
 * A group of settings: its label, a line of help under it when it needs one, and its rows in a
 * rounded hairline panel.
 */
export function Group({
	title,
	help,
	children,
}: {
	/** The group's label over its panel: "Engine". */
	title: string;
	/** A line under the label, when the group needs one. */
	help?: string;
	/** Its rows and blocks, parted by hairlines. */
	children: ReactNode;
}) {
	return (
		<section className="flex flex-col gap-2">
			<div className="flex flex-col gap-0.5 px-1">
				<h2 className="text-label-sm text-ink">{title}</h2>
				<Help help={help} />
			</div>
			<div className="flex flex-col divide-y divide-hairline rounded-md border border-hairline bg-canvas-elevated">
				{children}
			</div>
		</section>
	);
}

/**
 * One setting: its name and a line of help on the left, its control on the right; none for one
 * that can't be changed yet (a repository being added).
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
		<div className="flex items-center justify-between gap-6 px-4 py-3">
			<div className="flex min-w-0 flex-col gap-0.5">
				<p className="text-label-sm text-ink">{label}</p>
				<Help help={help} />
			</div>
			<div className="flex shrink-0 items-center gap-2">{children}</div>
		</div>
	);
}

/**
 * A setting that needs the panel's width (a list, a text to write, a table): its name and help,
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
	/** What takes the panel's width. */
	children: ReactNode;
}) {
	return (
		<div className="flex flex-col gap-3 px-4 py-3">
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
