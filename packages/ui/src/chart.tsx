import { useId } from "react";
import {
	Area,
	ComposedChart,
	Line,
	ResponsiveContainer,
	Tooltip,
	type TooltipContentProps,
	XAxis,
	YAxis,
} from "recharts";

// One line on a Chart: a value per label, how it is drawn, and its colour token.
// - `area`: the chart's subject, a line with a soft wash of its colour under it;
// - `line`: a thin line, such as a limit or something to compare with. Every line is solid:
//   colour, not dashes, tells them apart.
export type Series = {
	name: string;
	values: readonly number[];
	style: "area" | "line";
	tone: "link" | "mute" | "warning" | "error";
};

// Each tone's colour, as the theme's CSS variable, so a chart follows light and dark mode.
const COLORS: Record<Series["tone"], string> = {
	link: "var(--color-link)",
	mute: "var(--color-mute)",
	warning: "var(--color-warning)",
	error: "var(--color-error)",
};

const DOTS: Record<Series["tone"], string> = {
	link: "bg-link",
	mute: "bg-mute",
	warning: "bg-warning",
	error: "bg-error",
};

const SWATCHES: Record<Series["tone"], string> = {
	link: "border-link",
	mute: "border-mute",
	warning: "border-warning",
	error: "border-error",
};

// A line chart drawn by Recharts in DESIGN.md's manner: smooth lines on a bare plot, the legend
// at the top, a few dates along the bottom and no value axis, and on hover a card with each
// series' value that day. `labels` names each point ("Oct 11"); `format` writes a value
// ("1,240"); `label` names the chart for screen readers.
//
// For example, a month of usage against its budget and demand:
// <Chart labels={days} series={[used, budget, demand]} format={(n) => n.toLocaleString()} />
export function Chart({
	labels,
	series,
	format,
	label,
}: {
	labels: readonly string[];
	series: readonly Series[];
	format: (value: number) => string;
	label: string;
}) {
	const gradient = useId();
	return (
		<figure className="flex flex-col gap-3" aria-label={label}>
			<Legend series={series} />
			<div className="h-48">
				<ResponsiveContainer width="100%" height="100%">
					<ComposedChart data={rows(labels, series)} margin={{ top: 8, right: 4, left: 4 }}>
						<defs>
							<linearGradient id={gradient} x1="0" x2="0" y1="0" y2="1">
								<stop offset="0%" stopColor={COLORS.link} stopOpacity={0.28} />
								<stop offset="100%" stopColor={COLORS.link} stopOpacity={0} />
							</linearGradient>
						</defs>
						<XAxis
							dataKey="label"
							interval="preserveStartEnd"
							minTickGap={48}
							tickLine={false}
							axisLine={{ stroke: "var(--color-hairline)" }}
							tick={{ fill: "var(--color-faint)", fontSize: 12 }}
						/>
						<YAxis hide domain={[0, "auto"]} />
						<Tooltip
							cursor={{ stroke: "var(--color-hairline)" }}
							content={(props) => (
								<HoverCard {...props} series={series} labels={labels} format={format} />
							)}
						/>
						{series.map((line, index) => drawn(line, key(index), gradient))}
					</ComposedChart>
				</ResponsiveContainer>
			</div>
		</figure>
	);
}

// The chart's rows, one per label, each series' value under its key: for labels ["Oct 11",
// "Oct 12"] and one series of [3, 5], `[{ label: "Oct 11", s0: 3 }, { label: "Oct 12", s0: 5 }]`.
// A series with fewer values than labels leaves those days out (null), drawn as a gap.
export function rows(
	labels: readonly string[],
	series: readonly Series[],
): Record<string, string | number | null>[] {
	return labels.map((label, day) => ({
		label,
		...Object.fromEntries(series.map((line, index) => [key(index), line.values.at(day) ?? null])),
	}));
}

// A series' key in the rows: its position, so any name works.
function key(index: number): string {
	return `s${index}`;
}

// One series as Recharts draws it: the subject filled with the gradient, the others a thin line.
// Not animated, so a chart shows its numbers at once. A function returning Recharts' own element
// rather than a component: the chart reads its series from its direct children.
function drawn(line: Series, dataKey: string, gradient: string) {
	if (line.style === "area") {
		return (
			<Area
				key={dataKey}
				type="monotone"
				dataKey={dataKey}
				name={line.name}
				stroke={COLORS[line.tone]}
				strokeWidth={2}
				fill={`url(#${gradient})`}
				isAnimationActive={false}
				activeDot={{ r: 4 }}
			/>
		);
	}
	return (
		<Line
			key={dataKey}
			type="monotone"
			dataKey={dataKey}
			name={line.name}
			stroke={COLORS[line.tone]}
			strokeWidth={1.5}
			dot={false}
			isAnimationActive={false}
			activeDot={{ r: 4 }}
		/>
	);
}

// The names of the lines, top right, each with a short stroke in its colour.
function Legend({ series }: { series: readonly Series[] }) {
	return (
		<div className="flex flex-wrap justify-end gap-4">
			{series.map((line) => (
				<span key={line.name} className="flex items-center gap-1.5 text-body-sm text-mute">
					<span className={`w-3 border-t-2 ${SWATCHES[line.tone]}`} aria-hidden />
					{line.name}
				</span>
			))}
		</div>
	);
}

// The card on hover: the day, then each series' value that day. Read from the series themselves
// by the hovered day's position, rather than from what Recharts hands over, so its values keep
// their types. Nothing while nothing is hovered.
function HoverCard({
	active,
	label,
	series,
	labels,
	format,
}: Pick<TooltipContentProps<number, string>, "active" | "label"> & {
	series: readonly Series[];
	labels: readonly string[];
	format: (value: number) => string;
}) {
	const day = labels.findIndex((each) => each === label);
	if (!active || day === -1) return null;
	return (
		<div className="min-w-48 rounded-md border border-hairline bg-canvas-elevated p-3 shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.08)]">
			<p className="text-label-sm text-ink">{labels.at(day)}</p>
			<dl className="mt-2 flex flex-col gap-1">
				{series.map((line) => (
					<Value key={line.name} line={line} value={line.values.at(day)} format={format} />
				))}
			</dl>
		</div>
	);
}

// "● Used        1,240"; "–" for a day the series has no value.
function Value({
	line,
	value,
	format,
}: {
	line: Series;
	value: number | undefined;
	format: (value: number) => string;
}) {
	return (
		<div className="flex items-center gap-2 text-body-sm">
			<span className={`size-2 rounded-full ${DOTS[line.tone]}`} aria-hidden />
			<dt className="whitespace-nowrap text-mute">{line.name}</dt>
			<dd className="ms-auto ps-3 text-ink tabular-nums">{shown(value, format)}</dd>
		</div>
	);
}

function shown(value: number | undefined, format: (value: number) => string): string {
	if (value === undefined) return "–";
	return format(value);
}
