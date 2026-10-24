// A lane's status ring, as Linear marks its board's columns: how far along the board the lane
// stands, its circle filling clockwise from the top as the lanes go right, the first one's
// dashed and empty, the last one's full.
//
//   ◌ New   ◔ Drafting   ◑ Ready   ● Published
//
// `at` is the lane's place, from 0, `of` how many lanes there are.
export function Ring({ at, of }: { at: number; of: number }) {
	const share = shareOf(at, of);
	const pie = piePath(share);
	return (
		<svg viewBox="0 0 16 16" aria-hidden="true" className="size-3.5 shrink-0 text-mute">
			<circle
				cx="8"
				cy="8"
				r="6.5"
				fill="none"
				stroke="currentColor"
				strokeWidth="1.5"
				strokeDasharray={share === 0 ? "2 2" : undefined}
			/>
			<Pie path={pie} />
		</svg>
	);
}

function Pie({ path }: { path: string | null }) {
	if (path === null) return null;
	return <path d={path} fill="currentColor" />;
}

// How far along the board a lane stands, 0 for the first, 1 for the last; 0 for a board of one.
//
// | at | of | share |
// | -- | -- | ----- |
// | 0  | 4  | 0     |
// | 1  | 4  | 1/3   |
// | 3  | 4  | 1     |
// | 0  | 1  | 0     |
export function shareOf(at: number, of: number): number {
	if (of <= 1) return 0;
	return Math.min(Math.max(at / (of - 1), 0), 1);
}

// The pie filling `share` of the ring's inner circle (radius 3.5, centred in a 16 × 16 box),
// clockwise from the top, as an SVG path; none for nothing to fill.
//
// | share | path                                         |
// | ----- | -------------------------------------------- |
// | 0     | none                                         |
// | 0.25  | a quarter: top to the right                  |
// | 0.5   | the right half                               |
// | 1     | the whole circle, as two half arcs           |
export function piePath(share: number): string | null {
	const r = 3.5;
	if (share <= 0) return null;
	if (share >= 1) return `M 8 ${8 - r} A ${r} ${r} 0 1 1 8 ${8 + r} A ${r} ${r} 0 1 1 8 ${8 - r} Z`;
	const angle = 2 * Math.PI * share;
	const x = round(8 + r * Math.sin(angle));
	const y = round(8 - r * Math.cos(angle));
	const large = share > 0.5 ? 1 : 0;
	return `M 8 8 L 8 ${8 - r} A ${r} ${r} 0 ${large} 1 ${x} ${y} Z`;
}

function round(value: number): number {
	return Math.round(value * 1000) / 1000;
}
