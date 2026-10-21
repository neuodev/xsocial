import { cx } from "class-variance-authority";
import { Pie, PieChart } from "recharts";

import { COLORS, DOTS, type Tone } from "@/tones";

// One part of a Donut: what it is, how many, its colour, and in a line what puts something in it
// ("Posted or commented in the last 30 days"), so a reader knows what was counted.
export type Slice = {
	name: string;
	value: number;
	tone: Tone;
	detail?: string;
};

// A ring split into parts of one whole, as Recharts draws it, with the headline in its hole and,
// beside it, each part: its name, then its share of the whole with how many in brackets, so the
// count reads as the share's, then on the line below what puts something in it:
//
//    ╭──────╮      ● Active                     13% (167 leads)
//   │  13%   │       Posted or commented in the last 30 days
//   │ active │     ● Quiet                    87% (1,165 leads)
//    ╰──────╯        Nothing collected in the last 30 days
//
// For parts of one whole only: the slices must add up to it, and two to four of them read best.
// A whole of 0 draws an empty grey ring and no shares. Not animated, so it shows its numbers at
// once. `label` names the chart for screen readers; `format` writes a count with what it counts
// ("1,165 leads").
export function Donut({
	slices,
	center,
	format,
	label,
}: {
	slices: readonly Slice[];
	center: { value: string; caption: string };
	format: (value: number) => string;
	label: string;
}) {
	const percents = shares(slices.map((slice) => slice.value));
	return (
		<figure className="flex flex-wrap items-center gap-6" aria-label={label}>
			<div className="relative size-36 shrink-0">
				<PieChart width={144} height={144}>
					<Pie
						data={ring(slices)}
						dataKey="value"
						innerRadius={52}
						outerRadius={70}
						startAngle={90}
						endAngle={-270}
						stroke="var(--color-canvas-elevated)"
						strokeWidth={2}
						isAnimationActive={false}
					/>
				</PieChart>
				<div className="absolute inset-0 flex flex-col items-center justify-center">
					<span className="text-heading-md text-ink tabular-nums">{center.value}</span>
					<span className="text-body-sm text-mute">{center.caption}</span>
				</div>
			</div>
			<dl className="flex min-w-56 flex-1 flex-col gap-3">
				{slices.map((slice, index) => (
					<Part key={slice.name} slice={slice} share={percents.at(index)} format={format} />
				))}
			</dl>
		</figure>
	);
}

// The slices as the ring draws them, each with its colour; a whole of 0 as one grey ring, since
// Recharts draws nothing for parts that are all 0.
//
// For [{ value: 3, tone: "link" }, { value: 1, tone: "mute" }]:
// `[{ value: 3, fill: "var(--color-link)" }, { value: 1, fill: "var(--color-mute)" }]`.
function ring(slices: readonly Slice[]): { value: number; fill: string }[] {
	if (slices.every((slice) => slice.value === 0))
		return [{ value: 1, fill: "var(--color-hairline)" }];
	return slices.map((slice) => ({ value: slice.value, fill: COLORS[slice.tone] }));
}

// "● Active   13% (167 leads)", then its detail on the line below.
function Part({
	slice,
	share,
	format,
}: {
	slice: Slice;
	share: number | null | undefined;
	format: (value: number) => string;
}) {
	return (
		<div className="flex flex-col gap-0.5">
			<div className="flex items-center gap-2">
				<span className={cx("size-2 shrink-0 rounded-full", DOTS[slice.tone])} aria-hidden />
				<dt className="text-body-md text-ink">{slice.name}</dt>
				<dd className="ms-auto ps-3 text-body-md tabular-nums">
					<span className="text-label-sm text-ink">{percent(share)}</span>
					<span className="text-mute"> ({format(slice.value)})</span>
				</dd>
			</div>
			<Detail detail={slice.detail} />
		</div>
	);
}

function Detail({ detail }: { detail: string | undefined }) {
	if (detail === undefined) return null;
	return <dd className="ps-4 text-body-sm text-mute">{detail}</dd>;
}

function percent(share: number | null | undefined): string {
	if (share === null || share === undefined) return "–";
	return `${share}%`;
}

// Each part's share of the whole, in whole percents that add up to exactly 100: each part gets
// its share rounded down, and the points left over go, one each, to the parts that lost the most
// in rounding (the largest remainder method). Rounding each part on its own could add up to 99 or
// 101, which a reader adding the legend up would catch. Null for every part of a whole of 0.
//
// | values        | exact                | rounded down | left over | shares       |
// | ------------- | -------------------- | ------------ | --------- | ------------ |
// | [172, 1160]   | 12.91, 87.09         | 12, 87       | 1 → 172's | [13, 87]     |
// | [1, 1, 1]     | 33.33, 33.33, 33.33  | 33, 33, 33   | 1 → first | [34, 33, 33] |
// | [1, 0]        | 100, 0               | 100, 0       | 0         | [100, 0]     |
// | [0, 0]        | –                    | –            | –         | [null, null] |
export function shares(values: readonly number[]): (number | null)[] {
	const whole = values.reduce((sum, value) => sum + value, 0);
	if (whole === 0) return values.map(() => null);
	const exact = values.map((value) => (value / whole) * 100);
	const floors = exact.map(Math.floor);
	const left = 100 - floors.reduce((sum, floor) => sum + floor, 0);
	// The parts by what rounding down took from them, most first; ties keep their order.
	const order = exact
		.map((share, index) => ({ index, lost: share - Math.floor(share) }))
		.sort((a, b) => b.lost - a.lost)
		.map((part) => part.index);
	const raised = new Set(order.slice(0, left));
	return floors.map((floor, index) => (raised.has(index) ? floor + 1 : floor));
}
