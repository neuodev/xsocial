import { type PointerEvent, useId, useState } from "react";

import { area, curve, type Point, points, top } from "@/curve";

// One line on a Chart: a value per label, how it is drawn, and its colour token.
// - `area`: the chart's subject, a line with a soft wash of its colour under it;
// - `line`: a thin solid reference line, such as a limit;
// - `dashed`: a thin dashed line, for something estimated rather than measured.
export type Series = {
	name: string;
	values: readonly number[];
	style: "area" | "line" | "dashed";
	tone: "link" | "mute" | "warning";
};

const STROKES: Record<Series["tone"], string> = {
	link: "stroke-link",
	mute: "stroke-mute",
	warning: "stroke-warning",
};

const SWATCHES: Record<Series["tone"], string> = {
	link: "border-link",
	mute: "border-mute",
	warning: "border-warning",
};

const DOTS: Record<Series["tone"], string> = {
	link: "bg-link",
	mute: "bg-mute",
	warning: "bg-warning",
};

// The plot's own units; the SVG stretches to its box, and its strokes keep their width.
const WIDTH = 600;
const HEIGHT = 160;

// A line chart in the manner of Linear's cycle charts: smooth lines on a bare plot, a legend at
// the top, a few dates along the bottom, and on hover a guide line with each series' value that
// day. `labels` names each point ("Oct 11"); `format` writes a value ("1,240"). There is no
// axis: the top sits a little above the highest value (curve.ts, `top`), reference lines carry
// their value at their end, and the rest is read on hover.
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
	const [hovered, setHovered] = useState<number | null>(null);
	const max = top(Math.max(0, ...series.flatMap((line) => line.values)));
	const plot = { width: WIDTH, height: HEIGHT, max };

	// The point under the pointer, by its distance along the plot.
	function hover(event: PointerEvent<HTMLDivElement>) {
		const box = event.currentTarget.getBoundingClientRect();
		const along = (event.clientX - box.left) / box.width;
		const index = Math.round(along * (labels.length - 1));
		setHovered(Math.max(0, Math.min(labels.length - 1, index)));
	}

	return (
		<figure className="flex flex-col gap-3" aria-label={label}>
			<Legend series={series} />
			<div className="relative h-44">
				<svg
					viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
					preserveAspectRatio="none"
					className="absolute inset-0 size-full overflow-visible"
					aria-hidden
				>
					<line
						x1={0}
						x2={WIDTH}
						y1={HEIGHT}
						y2={HEIGHT}
						className="stroke-hairline"
						vectorEffect="non-scaling-stroke"
					/>
					{series.map((line) => (
						<Line key={line.name} line={line} pts={points(line.values, plot)} />
					))}
				</svg>
				{series.map((line) => (
					<LineLabel key={line.name} line={line} max={max} format={format} />
				))}
				<Hover index={hovered} labels={labels} series={series} max={max} format={format} />
				<div
					className="absolute inset-0"
					onPointerMove={hover}
					onPointerLeave={() => setHovered(null)}
				/>
			</div>
			<Dates labels={labels} />
		</figure>
	);
}

// The names of the lines, top right, each with a short stroke in its style.
function Legend({ series }: { series: readonly Series[] }) {
	return (
		<div className="flex flex-wrap justify-end gap-4">
			{series.map((line) => (
				<LegendItem key={line.name} line={line} />
			))}
		</div>
	);
}

function LegendItem({ line }: { line: Series }) {
	const dash = line.style === "dashed" ? "border-dashed" : "border-solid";
	return (
		<span className="flex items-center gap-1.5 text-body-sm text-mute">
			<span className={`w-3 border-t-2 ${dash} ${SWATCHES[line.tone]}`} aria-hidden />
			{line.name}
		</span>
	);
}

// A reference line's name and value, just above its right end: "Budget 400". The chart has no
// axis, so this is what tells a limit from the scale; the lines it measures are read on hover.
// Nothing for the other styles.
//
// | series                         | label         |
// | ------------------------------ | ------------- |
// | Budget, style line, last 400   | "Budget 400"  |
// | Used, style area               | none          |
function LineLabel({
	line,
	max,
	format,
}: {
	line: Series;
	max: number;
	format: (value: number) => string;
}) {
	if (line.style !== "line") return null;
	const value = line.values.at(-1) ?? 0;
	const from = 100 - (Math.min(value, max) / max) * 100;
	return (
		<span
			className="pointer-events-none absolute right-0 -translate-y-full pb-1 text-eyebrow text-mute tabular-nums"
			style={{ top: `${from}%` }}
		>
			{line.name} {format(value)}
		</span>
	);
}

function Line({ line, pts }: { line: Series; pts: Point[] }) {
	const id = useId();
	const stroke = STROKES[line.tone];
	if (line.style === "area") {
		return (
			<g>
				<defs>
					<linearGradient id={id} x1="0" x2="0" y1="0" y2="1">
						<stop offset="0%" style={{ stopColor: "var(--color-link)", stopOpacity: 0.28 }} />
						<stop offset="100%" style={{ stopColor: "var(--color-link)", stopOpacity: 0 }} />
					</linearGradient>
				</defs>
				<path d={area(pts, HEIGHT)} fill={`url(#${id})`} />
				<path
					d={curve(pts)}
					fill="none"
					strokeWidth={2}
					className={stroke}
					vectorEffect="non-scaling-stroke"
				/>
			</g>
		);
	}
	const dashes = line.style === "dashed" ? "4 4" : undefined;
	return (
		<path
			d={curve(pts)}
			fill="none"
			strokeWidth={1.5}
			strokeDasharray={dashes}
			className={stroke}
			vectorEffect="non-scaling-stroke"
		/>
	);
}

// A handful of dates under the plot, evenly spread, the first and last at the edges.
//
// | points | dates shown                 |
// | ------ | --------------------------- |
// | 30     | 1st, 8th, 15th, 22nd, 30th  |
// | 3      | all three                   |
function Dates({ labels }: { labels: readonly string[] }) {
	const last = labels.length - 1;
	const count = Math.min(labels.length, 5);
	const shown = Array.from({ length: count }, (_, i) =>
		count > 1 ? Math.round((i * last) / (count - 1)) : 0,
	);
	return (
		<div className="relative h-4">
			{shown.map((index) => (
				<DateTick key={index} index={index} last={last} text={labels.at(index)} />
			))}
		</div>
	);
}

function DateTick({
	index,
	last,
	text,
}: {
	index: number;
	last: number;
	text: string | undefined;
}) {
	const at = last > 0 ? (index / last) * 100 : 50;
	const align = edgeAlign(index, last);
	return (
		<span
			className={`absolute top-0 text-eyebrow whitespace-nowrap text-faint ${align}`}
			style={{ left: `${at}%` }}
		>
			{text}
		</span>
	);
}

// Keeps the first and last labels inside the chart: the first starts at its point, the last ends
// at it, the others are centred on theirs.
function edgeAlign(index: number, last: number): string {
	if (index === 0) return "";
	if (index === last) return "-translate-x-full";
	return "-translate-x-1/2";
}

// The guide line, the dots and the values of the hovered point; nothing until one is hovered.
function Hover({
	index,
	labels,
	series,
	max,
	format,
}: {
	index: number | null;
	labels: readonly string[];
	series: readonly Series[];
	max: number;
	format: (value: number) => string;
}) {
	if (index === null) return null;
	const last = labels.length - 1;
	const at = last > 0 ? (index / last) * 100 : 50;
	// The card sits on the side with more room, so it never leaves the chart.
	const side = index > last / 2 ? "right-full me-3" : "left-full ms-3";
	return (
		<div
			className="pointer-events-none absolute inset-y-0 border-hairline border-l"
			style={{ left: `${at}%` }}
		>
			{series.map((line) => (
				<Dot key={line.name} line={line} index={index} max={max} />
			))}
			<div
				className={`absolute top-2 ${side} min-w-48 rounded-md border border-hairline bg-canvas-elevated p-3 shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.08)]`}
			>
				<p className="text-label-sm text-ink">{labels.at(index)}</p>
				<dl className="mt-2 flex flex-col gap-1">
					{series.map((line) => (
						<Value key={line.name} line={line} index={index} format={format} />
					))}
				</dl>
			</div>
		</div>
	);
}

function Dot({ line, index, max }: { line: Series; index: number; max: number }) {
	const value = line.values.at(index) ?? 0;
	const from = 100 - (Math.min(value, max) / max) * 100;
	return (
		<span
			className={`absolute size-2 -translate-x-1/2 -translate-y-1/2 rounded-full ring-2 ring-canvas-elevated ${DOTS[line.tone]}`}
			style={{ top: `${from}%`, left: 0 }}
		/>
	);
}

function Value({
	line,
	index,
	format,
}: {
	line: Series;
	index: number;
	format: (value: number) => string;
}) {
	const value = line.values.at(index) ?? 0;
	return (
		<div className="flex items-center gap-2 text-body-sm">
			<span className={`size-2 rounded-full ${DOTS[line.tone]}`} aria-hidden />
			<dt className="whitespace-nowrap text-mute">{line.name}</dt>
			<dd className="ms-auto ps-3 text-ink tabular-nums">{format(value)}</dd>
		</div>
	);
}
