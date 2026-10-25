// History's empty state's art: snapshots hung on a line, pinned, the last one dashed and empty,
// as the version still to be saved. Drawn in the panel's own colours (DESIGN.md's tokens, never
// hex), as the other empty states' art is, so it reads in light and dark alike, every line
// standing clear of the panel, brighter from the oldest snapshot to the one to come:
//
// | part                               | token     | dark on #111111   | light on #ffffff  |
// | ---------------------------------- | --------- | ----------------- | ----------------- |
// | the line                           | mute      | #8f8f8f           | #8f8f8f           |
// | each snapshot's fill               | soft fill | #1f1f1f           | #f2f2f2           |
// | the oldest (left): edge and lines  | faint     | #6e6e6e           | #a1a1a1           |
// | the middle one's edge              | body      | #a1a1a1           | #4d4d4d           |
// | the middle one's lines             | mute      | #8f8f8f           | #8f8f8f           |
// | the one to come (dashed), the pins | ink       | #ededed           | #171717           |
//
// Never the hairline: #2e2e2e on #111111 all but disappears.
//
// Its box is the drawing's own: the line runs x 10 to 130 from y 30; the snapshots, turned −6°
// and 6° about their pins, reach down to y 75.4 (the turned ones' outer corners), the middle one
// to 77; with the stroke's half width, the box is x 9 to 131, y 29 to 79, 122 × 50, drawn at
// 0.7, as Refs' wide pinboard is: 85 × 35.
export function SnapshotsArt() {
	return (
		<svg
			xmlns="http://www.w3.org/2000/svg"
			width="85"
			height="35"
			viewBox="9 29 122 50"
			fill="none"
			strokeWidth="1.5"
			strokeLinecap="round"
			strokeLinejoin="round"
			aria-hidden="true"
		>
			<path d="M10,30 Q70,48 130,30" className="stroke-mute" />
			<g transform="rotate(-6 37 36)">
				<rect
					x="22"
					y="36"
					width="30"
					height="38"
					rx="3"
					className="fill-hairline-soft stroke-faint"
				/>
				<path d="M28,50 L44,48 M28,57 L40,56" className="stroke-faint" />
			</g>
			<rect
				x="56"
				y="39"
				width="30"
				height="38"
				rx="3"
				className="fill-hairline-soft stroke-body"
			/>
			<path d="M62,52 L80,52 M62,59 L74,59" className="stroke-mute" />
			<rect
				x="92"
				y="36"
				width="30"
				height="38"
				rx="3"
				transform="rotate(6 107 36)"
				strokeDasharray="3 3"
				className="fill-hairline-soft stroke-ink"
			/>
			<circle cx="37" cy="36" r="2.5" className="fill-ink" />
			<circle cx="71" cy="39" r="2.5" className="fill-ink" />
			<circle cx="107" cy="36" r="2.5" className="fill-ink" />
		</svg>
	);
}
