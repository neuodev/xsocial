import { cx } from "class-variance-authority";
import { Bar, BarChart, ReferenceLine, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";

import { HoverCard } from "@/chart";
import { COLORS, DOTS, type Tone } from "@/tones";

// One kind of bar on a Bars chart: a count per label and its colour token. `below` hangs its bars
// under the zero line, for what takes away (leads removed against leads added); the count itself
// stays positive, and the hover card shows it so.
export type Column = {
	name: string;
	values: readonly number[];
	tone: Tone;
	below?: boolean;
};

// A bar chart drawn by Recharts in the manner of `Chart`: the legend at the top, the labels along
// the bottom and no value axis, and on hover a card with each kind's count. One column per label,
// its kinds stacked: the ones above the zero line on top of each other, the `below` ones under it.
// `label` names the chart for screen readers; `format` writes a count ("1,240").
//
// For example, leads added and removed each week:
//
//   ▆           ▃
//   █     ▂     █
//   ─────────────────
//         ▔     ▔
//   Oct 5 Oct 12 Oct 19
//
// <Bars labels={weeks} columns={[added, { ...removed, below: true }]} format={count} />
export function Bars({
	labels,
	columns,
	format,
	label,
}: {
	labels: readonly string[];
	columns: readonly Column[];
	format: (value: number) => string;
	label: string;
}) {
	return (
		<figure className="flex flex-col gap-3" aria-label={label}>
			<Legend columns={columns} />
			<div className="h-48">
				<ResponsiveContainer width="100%" height="100%">
					<BarChart data={bars(labels, columns)} margin={{ top: 8, right: 4, left: 4 }}>
						<XAxis
							dataKey="label"
							interval="preserveStartEnd"
							minTickGap={24}
							tickLine={false}
							axisLine={false}
							tick={{ fill: "var(--color-faint)", fontSize: 12 }}
						/>
						<YAxis hide domain={["auto", "auto"]} />
						<ReferenceLine y={0} stroke="var(--color-hairline)" />
						<Tooltip
							cursor={{ fill: "var(--color-hairline-soft)" }}
							content={(props) => (
								<HoverCard {...props} series={columns} labels={labels} format={format} />
							)}
						/>
						{columns.map((column, index) => (
							<Bar
								key={column.name}
								dataKey={key(index)}
								name={column.name}
								stackId="column"
								fill={COLORS[column.tone]}
								radius={2}
								maxBarSize={32}
								isAnimationActive={false}
							/>
						))}
					</BarChart>
				</ResponsiveContainer>
			</div>
		</figure>
	);
}

// The chart's rows, one per label, each kind's count under its key, negative for a `below` one so
// its bar hangs under the zero line; a label a kind has no count for is 0, no bar.
//
// For labels ["Oct 5", "Oct 12"], added [280, 743] and removed [0, 4] below:
// `[{ label: "Oct 5", b0: 280, b1: 0 }, { label: "Oct 12", b0: 743, b1: -4 }]`.
export function bars(
	labels: readonly string[],
	columns: readonly Column[],
): Record<string, string | number>[] {
	return labels.map((label, at) => ({
		label,
		...Object.fromEntries(columns.map((column, index) => [key(index), height(column, at)])),
	}));
}

// A kind's bar at a label: its count, under the line when `below`, 0 when it has none there.
function height(column: Column, at: number): number {
	const value = column.values.at(at);
	if (value === undefined) return 0;
	// `0 - value` rather than `-value`, which turns a count of 0 into -0.
	if (column.below) return 0 - value;
	return value;
}

// A kind's key in the rows: its position, so any name works.
function key(index: number): string {
	return `b${index}`;
}

// The names of the kinds, top right, each with a small square in its colour.
function Legend({ columns }: { columns: readonly Column[] }) {
	return (
		<div className="flex flex-wrap justify-end gap-4">
			{columns.map((column) => (
				<span key={column.name} className="flex items-center gap-1.5 text-body-sm text-mute">
					<span className={cx("size-2", DOTS[column.tone])} aria-hidden />
					{column.name}
				</span>
			))}
		</div>
	);
}
