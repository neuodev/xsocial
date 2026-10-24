import { Tooltip } from "@xsocial/ui";
import { Info } from "lucide-react";
import type { ReactNode } from "react";

import { count } from "@/format";

// A titled card, as the other screens' sections: the title, a sentence on what it shows, then
// what it shows. With `notes`, the fine print on how it is counted sits behind an (i) beside the
// title, shown on hover or keyboard focus, so it is one move away without crowding the chart:
//
//   Active leads (i)
//   Of the 1,332 leads on your list today, 167 posted or commented in the last 30 days.
//   [the chart]
//
// `look` is `card` on a screen of sections (Analytics), or `open` on a page about one thing (a
// lead's), Linear-style: no box, each section after the first under a hairline.
export function Section({
	title,
	help,
	notes,
	look = "card",
	children,
}: {
	title: string;
	help: string;
	notes?: readonly string[];
	look?: "card" | "open";
	children: ReactNode;
}) {
	return (
		<section className={`flex flex-col gap-4 ${LOOKS[look]}`}>
			<div>
				<div className="flex items-center gap-1.5">
					<h2 className="text-label-sm text-ink">{title}</h2>
					<Notes notes={notes} />
				</div>
				<p className="text-body-sm text-mute">{help}</p>
			</div>
			{children}
		</section>
	);
}

const LOOKS = {
	card: "rounded-md border border-hairline bg-canvas-elevated p-5",
	open: "border-hairline py-8 not-first:border-t",
};

// The (i) beside a title, and on it the fine print: what counts and what is left out. A button,
// so the keyboard reaches it too; it does nothing when pressed.
export function Notes({ notes }: { notes: readonly string[] | undefined }) {
	if (notes === undefined) return null;
	return (
		<Tooltip label="How it's counted" points={notes}>
			<button
				type="button"
				aria-label="How it's counted"
				className="flex size-5 cursor-help items-center justify-center rounded-full text-faint transition-colors hover:text-ink"
			>
				<Info className="size-3.5" aria-hidden />
			</button>
		</Tooltip>
	);
}

// A number in a tile: what it counts, how many, and with `share` its part of a whole, said in
// full ("13% of your list"), so the tile reads on its own.
export type TileData = { label: string; value: number | null; share: string | null };

// A row of tiles, two to six across as the window widens.
export function Tiles({ tiles }: { tiles: readonly TileData[] }) {
	return (
		<dl className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-6">
			{tiles.map((tile) => (
				<Tile key={tile.label} tile={tile} />
			))}
		</dl>
	);
}

function Tile({ tile }: { tile: TileData }) {
	return (
		<div className="flex flex-col gap-1 rounded-sm bg-hairline-soft p-3">
			<dt className="text-body-sm text-mute">{tile.label}</dt>
			<dd className="text-heading-md text-ink tabular-nums">{shown(tile.value)}</dd>
			<Share share={tile.share} />
		</div>
	);
}

// A tile's number; "–" when there is none to show, such as an average of no weeks.
function shown(value: number | null): string {
	if (value === null) return "–";
	return count(value);
}

function Share({ share }: { share: string | null }) {
	if (share === null) return null;
	return <dd className="text-body-sm text-faint">{share}</dd>;
}

// A part's share of a whole, as a whole percent; null without a whole to share.
//
// | part, whole | share   |
// | ----------- | ------- |
// | 3, 10       | `"30%"` |
// | 1, 3        | `"33%"` |
// | 0, 10       | `"0%"`  |
// | 0, 0        | null    |
export function rate(part: number, whole: number): string | null {
	if (whole === 0) return null;
	return `${Math.round((part / whole) * 100)}%`;
}
