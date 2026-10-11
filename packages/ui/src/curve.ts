// The geometry of Chart's lines: where each value sits in the plot, and the SVG path through
// those points. Pure, so each case is a test (curve.test.ts).

export type Point = { x: number; y: number };

// Where `values` sit in a `width` × `height` plot, spread evenly from the left edge to the right
// one, 0 at the bottom and `max` at the top. A single value sits in the middle.
//
// | values      | width × height, max | points                                |
// | ----------- | ------------------- | ------------------------------------- |
// | [0, 50, 100]| 100 × 50, 100       | (0, 50) (50, 25) (100, 0)             |
// | [10]        | 100 × 50, 20        | (50, 25)                              |
// | []          | any                 | none                                  |
export function points(
	values: readonly number[],
	plot: { width: number; height: number; max: number },
): Point[] {
	const { width, height, max } = plot;
	const step = values.length > 1 ? width / (values.length - 1) : 0;
	const offset = values.length > 1 ? 0 : width / 2;
	return values.map((value, index) => ({
		x: offset + index * step,
		y: height - (Math.min(value, max) / max) * height,
	}));
}

// A smooth SVG path through `points` that never overshoots them: between two equal values it
// stays flat, and it never dips below zero or rises past a peak, as a plain spline would. This is
// the monotone cubic of Fritsch and Carlson, the "monotoneX" curve of d3 and most chart tools.
//
// | points                  | path                                  |
// | ----------------------- | ------------------------------------- |
// | none                    | ""                                    |
// | one, (5, 5)             | "M5,5"                                |
// | two, (0, 10) (10, 0)    | a straight line: "M0,10 C3.33,6.67 …" |
export function curve(pts: readonly Point[]): string {
	const first = pts.at(0);
	if (first === undefined) return "";
	if (pts.length === 1) return `M${round(first.x)},${round(first.y)}`;

	const tangents = slopes(pts);
	const segments = pts.slice(1).map((end, index) => {
		const start = pts.at(index) ?? end;
		const startSlope = tangents.at(index) ?? 0;
		const endSlope = tangents.at(index + 1) ?? 0;
		const third = (end.x - start.x) / 3;
		const c1 = { x: start.x + third, y: start.y + startSlope * third };
		const c2 = { x: end.x - third, y: end.y - endSlope * third };
		return `C${round(c1.x)},${round(c1.y)} ${round(c2.x)},${round(c2.y)} ${round(end.x)},${round(end.y)}`;
	});
	return [`M${round(first.x)},${round(first.y)}`, ...segments].join(" ");
}

// The same path closed down to the plot's bottom, for the area under a line.
export function area(pts: readonly Point[], height: number): string {
	const first = pts.at(0);
	const last = pts.at(-1);
	if (first === undefined || last === undefined) return "";
	return `${curve(pts)} L${round(last.x)},${height} L${round(first.x)},${height} Z`;
}

// Each point's tangent, limited so the curve stays monotone between points: zero at a peak or a
// valley, and never steeper than three times either neighbouring secant.
function slopes(pts: readonly Point[]): number[] {
	const secants = pts.slice(1).map((end, index) => {
		const start = pts.at(index) ?? end;
		const run = end.x - start.x;
		return run === 0 ? 0 : (end.y - start.y) / run;
	});
	return pts.map((_, index) => {
		const before = secants.at(index - 1);
		const after = secants.at(index);
		if (index === 0 || before === undefined) return after ?? 0;
		if (after === undefined) return before;
		if (before * after <= 0) return 0;
		const mean = (before + after) / 2;
		const limit = 3 * Math.min(Math.abs(before), Math.abs(after));
		return Math.sign(mean) * Math.min(Math.abs(mean), limit);
	});
}

// The top of a chart's scale: the smallest round number (1, 2 or 5 times a power of ten) at or
// above the highest value, so the top line reads as a plain number. At least 1, so a chart of
// zeros still has a scale.
//
// | highest | top   |
// | ------- | ----- |
// | 0       | 1     |
// | 7       | 10    |
// | 180     | 200   |
// | 200     | 200   |
// | 3,400   | 5,000 |
export function top(highest: number): number {
	if (highest <= 1) return 1;
	const power = 10 ** Math.floor(Math.log10(highest));
	const steps = [1, 2, 5, 10].map((step) => step * power);
	return steps.find((step) => step >= highest) ?? 10 * power;
}

// Two decimals keep the path short without a visible difference.
function round(value: number): number {
	return Math.round(value * 100) / 100;
}
