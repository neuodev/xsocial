// Drafts' empty state's art: three index cards fanned from one corner, the front one written on,
// as posts being written are. Drawn in the panel's own colours (DESIGN.md's tokens, never hex),
// so it reads in light and dark alike, every edge standing clear of the panel, brighter toward
// the front card, where the eye lands; each back card filled as the panel is, so the one in
// front hides what it covers:
//
// | part              | token                 | dark on #111111   | light on #ffffff  |
// | ----------------- | --------------------- | ----------------- | ----------------- |
// | back card, left   | faint                 | #6e6e6e           | #a1a1a1           |
// | back card, right  | mute                  | #8f8f8f           | #8f8f8f           |
// | front card        | ink edge, soft fill   | #ededed, #1f1f1f  | #171717, #f2f2f2  |
// | its lines         | body                  | #a1a1a1           | #4d4d4d           |
//
// Never the hairline: #2e2e2e on #111111 all but disappears.
//
// Its box is cropped to the cards, so their left edge lines up with the title and text under it:
// the back cards, turned −14° and 12° about (70, 100), reach from x 24.9 (the left one's top
// corner) to 112.8 (the right one's), and y 21.4 to 104.8; with the stroke's half width, the box
// is x 24 to 114, y 20 to 106, 90 × 86, drawn at 72 × 69.
export function CardsArt() {
	return (
		<svg
			xmlns="http://www.w3.org/2000/svg"
			width="72"
			height="69"
			viewBox="24 20 90 86"
			fill="none"
			strokeWidth="1.5"
			strokeLinecap="round"
			strokeLinejoin="round"
			aria-hidden="true"
		>
			<rect
				x="42"
				y="26"
				width="56"
				height="72"
				rx="7"
				transform="rotate(-14 70 100)"
				className="fill-canvas-elevated stroke-faint"
			/>
			<rect
				x="42"
				y="26"
				width="56"
				height="72"
				rx="7"
				transform="rotate(12 70 100)"
				className="fill-canvas-elevated stroke-mute"
			/>
			<rect x="42" y="24" width="56" height="74" rx="7" className="fill-hairline-soft stroke-ink" />
			<path d="M52,40 L88,40 M52,50 L88,50 M52,60 L76,60" className="stroke-body" />
		</svg>
	);
}
