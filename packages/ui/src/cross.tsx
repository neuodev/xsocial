// One arm of a Cross: what it counts and how many.
export type Arm = { name: string; value: number };

// The drawing's size, its centre, how long an arm is, and how far past an arm's end its label
// sits, in its own units, about pixels as it is drawn at most 440 wide. Wider than tall, so the
// side arms' names ("Not judged") fit beside them.
const WIDTH = 440;
const HEIGHT = 320;
const CENTRE_X = WIDTH / 2;
const CENTRE_Y = HEIGHT / 2;
const ARM = 90;
const LABEL = 30;

// Each arm's share of all, as a cross of arms the way GitHub draws a profile's activity overview:
// an arm a kind, evenly around the centre from the top clockwise (four make a cross: top, right,
// bottom, left), each with a point as far out as its share of all, the points joined into a
// filled shape, and past each arm's end its share and name. `label` names the chart for screen
// readers, read with each arm's share. Nothing when every arm is 0.
//
//               18%
//               High
//                │
//   9% ──────────●──────── 27%
//   Not judged  ╱ ╲        Medium
//              ●───●
//               │
//              45%
//              Low
export function Cross({ arms, label }: { arms: readonly Arm[]; label: string }) {
	const points = corners(arms);
	if (points.length === 0) return null;
	const shape = points.map((point) => `${point.x},${point.y}`).join(" ");
	return (
		<figure aria-label={`${label}: ${spoken(points)}`} className="flex justify-center">
			<svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} className="w-full max-w-110" aria-hidden>
				{points.map((point) => (
					<line
						key={point.name}
						x1={CENTRE_X}
						y1={CENTRE_Y}
						x2={point.endX}
						y2={point.endY}
						className="stroke-link"
						strokeWidth={2}
					/>
				))}
				<polygon points={shape} className="fill-link/30 stroke-link" strokeWidth={2} />
				{points.map((point) => (
					<circle
						key={point.name}
						cx={point.x}
						cy={point.y}
						r={4}
						className="fill-canvas-elevated stroke-link"
						strokeWidth={2}
					/>
				))}
				{points.map((point) => (
					<ArmLabel key={point.name} point={point} />
				))}
			</svg>
		</figure>
	);
}

// "18%" over "High", past the arm's end: centred over and under the cross, beside it to its
// right and left.
function ArmLabel({ point }: { point: Corner }) {
	return (
		<text x={point.labelX} y={point.labelY} textAnchor={point.anchor} className="text-body-sm">
			<tspan x={point.labelX} className="fill-ink">
				{point.percent}%
			</tspan>
			<tspan x={point.labelX} dy="1.3em" className="fill-mute">
				{point.name}
			</tspan>
		</text>
	);
}

// An arm, placed: its point, its end, where its label sits and how it is anchored.
export type Corner = {
	name: string;
	percent: number;
	x: number;
	y: number;
	endX: number;
	endY: number;
	labelX: number;
	labelY: number;
	anchor: "start" | "middle" | "end";
};

// Each arm placed: the arms evenly around the centre from the top, clockwise; each point as far
// out as the arm's share of all; its label past the arm's end. None when every arm is 0.
//
// For High 2, Medium 3, Low 5, Not judged 0 (shares 20%, 30%, 50%, 0%): High's point 18 above the
// centre (20% of 90), Medium's 27 to its right, Low's 45 below, Not judged's on the centre.
export function corners(arms: readonly Arm[]): Corner[] {
	const total = arms.reduce((sum, arm) => sum + arm.value, 0);
	if (total <= 0) return [];
	return arms.map((arm, index) => {
		const angle = (index / arms.length) * 2 * Math.PI - Math.PI / 2;
		const share = arm.value / total;
		const along = (length: number) => ({
			x: round(CENTRE_X + Math.cos(angle) * length),
			y: round(CENTRE_Y + Math.sin(angle) * length),
		});
		const point = along(share * ARM);
		const end = along(ARM);
		const label = along(ARM + LABEL);
		return {
			name: arm.name,
			percent: Math.round(share * 100),
			x: point.x,
			y: point.y,
			endX: end.x,
			endY: end.y,
			labelX: label.x,
			// Two lines, so the label's middle sits on the arm's line.
			labelY: label.y - 6,
			anchor: anchorOf(Math.cos(angle)),
		};
	});
}

// How a label lines up with its arm: centred over or under the cross, starting to the right of
// a right arm, ending to the left of a left one.
function anchorOf(cos: number): Corner["anchor"] {
	if (cos > 0.3) return "start";
	if (cos < -0.3) return "end";
	return "middle";
}

// Each arm's share as a screen reader reads it: "High 18%, Medium 27%, Low 45%, Not judged 9%".
export function spoken(points: readonly Corner[]): string {
	return points.map((point) => `${point.name} ${point.percent}%`).join(", ");
}

// To a hundredth, so the drawing's numbers stay short.
function round(value: number): number {
	return Math.round(value * 100) / 100;
}
