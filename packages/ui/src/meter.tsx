import { cva } from "class-variance-authority";

/**
 * How close a count is to its limit (docs/visits.md, §3): under 80% of it, from 80%, or from
 * 100%. The same three values as `@xsocial/common`'s `VisitLevel`.
 */
export type MeterLevel = "calm" | "near" | "over";

/** The percent of the ring a full count fills. */
const FULL_PERCENT = 100;

/** The ring's centre and radius, in a 14 × 14 box, its 2px stroke drawn within it. */
const CENTRE = 7;
const RADIUS = 6;

/**
 * How much of the ring each part fills, in percent of its length: Xsocial's first, from the top,
 * then the member's own after it. Together they fill at most the whole ring, Xsocial's taking its
 * share first; with no limit, nothing is filled.
 *
 * | xsocial | own | limit | xsocialPercent | ownPercent |
 * | ------- | --- | ----- | -------------- | ---------- |
 * | 90      | 44  | 200   | 45             | 22         |
 * | 150     | 80  | 200   | 75             | 25         |
 * | 250     | 10  | 200   | 100            | 0          |
 * | 90      | 44  | null  | 0              | 0          |
 */
export function computeArcs(counts: { xsocial: number; own: number; limit: number | null }): {
	xsocialPercent: number;
	ownPercent: number;
} {
	if (counts.limit === null || counts.limit <= 0) return { xsocialPercent: 0, ownPercent: 0 };
	const xsocialPercent = Math.min((counts.xsocial / counts.limit) * FULL_PERCENT, FULL_PERCENT);
	const ownPercent = Math.min(
		(counts.own / counts.limit) * FULL_PERCENT,
		FULL_PERCENT - xsocialPercent,
	);
	return { xsocialPercent: round(xsocialPercent), ownPercent: round(ownPercent) };
}

/** Rounds a percent to two decimals, so the arcs' lengths read plainly in the markup. */
function round(percent: number): number {
	return Math.round(percent * 100) / 100;
}

/**
 * The Xsocial part's colour, by level: the accent while calm, the warning colour near the limit,
 * danger over it.
 */
const xsocialArc = cva("", {
	variants: {
		level: { calm: "text-accent", near: "text-modified", over: "text-danger" },
	},
});

/**
 * The member's own part's colour, by level: the quiet tertiary grey while calm; near or over,
 * the level's colour, lighter, so the two parts still read apart.
 */
const ownArc = cva("", {
	variants: {
		level: {
			calm: "text-fg-tertiary",
			near: "text-modified/50",
			over: "text-danger/50",
		},
	},
});

/**
 * A count against its limit as DESIGN.md's 14px status ring (§12): its track in the progress
 * track's grey, filled clockwise from the top in two parts, Xsocial's views then the member's
 * own, each its share of the limit (`computeArcs`), coloured by `level`. With no limit, only the
 * track shows. `label` is what a screen reader reads instead ("134 of 200 profiles today").
 *
 *     ◔  90 Xsocial's (accent) and 44 own (grey) of 200: 45% then 22% of the ring
 */
export function Meter({
	counts,
	level,
	label,
}: {
	counts: { xsocial: number; own: number; limit: number | null };
	level: MeterLevel;
	label: string;
}) {
	const arcs = computeArcs(counts);
	return (
		<svg viewBox="0 0 14 14" role="img" aria-label={label} className="size-3.5 shrink-0">
			<circle
				cx={CENTRE}
				cy={CENTRE}
				r={RADIUS}
				fill="none"
				strokeWidth="2"
				className="stroke-track"
			/>
			<Arc fromPercent={0} percent={arcs.xsocialPercent} className={xsocialArc({ level })} />
			<Arc
				fromPercent={arcs.xsocialPercent}
				percent={arcs.ownPercent}
				className={ownArc({ level })}
			/>
		</svg>
	);
}

/**
 * One part of the ring: `percent` of its length, starting `fromPercent` along it, clockwise from
 * the top; nothing for an empty part. The circle is measured as 100 long (`pathLength`), so the
 * dash is the percent itself, and turned a quarter back so it starts at the top.
 */
function Arc({
	fromPercent,
	percent,
	className,
}: {
	fromPercent: number;
	percent: number;
	className: string;
}) {
	if (percent <= 0) return null;
	return (
		<circle
			cx={CENTRE}
			cy={CENTRE}
			r={RADIUS}
			fill="none"
			stroke="currentColor"
			strokeWidth="2"
			pathLength={FULL_PERCENT}
			strokeDasharray={`${percent} ${FULL_PERCENT - percent}`}
			strokeDashoffset={-fromPercent}
			transform={`rotate(-90 ${CENTRE} ${CENTRE})`}
			className={className}
		/>
	);
}
