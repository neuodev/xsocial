// Refs' empty state's art: notes pinned to a board, each a kind of ref (lines of text, a quote,
// a picture beside a line), a little askew, a pin at the top of each. Drawn in the panel's own
// colours (DESIGN.md's tokens, never hex), as Drafts' cards and Channels' tile are, so it reads
// in light and dark alike, every line standing clear of the panel, brighter toward the front
// note and the pins, where the eye lands:
//
// | part                         | token               | dark on #111111   | light on #ffffff  |
// | ---------------------------- | ------------------- | ----------------- | ----------------- |
// | the board                    | faint               | #6e6e6e           | #a1a1a1           |
// | each note's fill             | soft fill           | #1f1f1f           | #f2f2f2           |
// | left note's edge             | body                | #a1a1a1           | #4d4d4d           |
// | right note's edge            | mute                | #8f8f8f           | #8f8f8f           |
// | front note's edge, the pins  | ink                 | #ededed           | #171717           |
// | the quote marks              | body                | #a1a1a1           | #4d4d4d           |
// | lines and the picture's ring | mute                | #8f8f8f           | #8f8f8f           |
//
// Never the hairline: #2e2e2e on #111111 all but disappears.
//
// Its box is the board's own: x 10 to 130, y 14 to 106; with the stroke's half width, x 9 to 131,
// y 13 to 107, 122 × 94, drawn at 0.7 (it is wider than Drafts' cards, drawn at 0.8, and reads
// as large at this size): 85 × 66.
export function PinboardArt() {
	return (
		<svg
			xmlns="http://www.w3.org/2000/svg"
			width="85"
			height="66"
			viewBox="9 13 122 94"
			fill="none"
			strokeWidth="1.5"
			strokeLinecap="round"
			strokeLinejoin="round"
			aria-hidden="true"
		>
			<rect x="10" y="14" width="120" height="92" rx="8" className="stroke-faint" />
			<rect
				x="22"
				y="28"
				width="40"
				height="30"
				rx="4"
				transform="rotate(-4 42 43)"
				className="fill-hairline-soft stroke-body"
			/>
			<path d="M29,40 L55,38 M29,48 L47,47" className="stroke-mute" />
			<rect
				x="72"
				y="26"
				width="46"
				height="36"
				rx="4"
				transform="rotate(3 95 44)"
				className="fill-hairline-soft stroke-mute"
			/>
			<path d="M84,46 Q84,38 90,36 M94,46 Q94,38 100,36" strokeWidth="2" className="stroke-body" />
			<rect
				x="40"
				y="68"
				width="52"
				height="28"
				rx="4"
				transform="rotate(-2 66 82)"
				className="fill-hairline-soft stroke-ink"
			/>
			<circle cx="52" cy="82" r="4" className="stroke-mute" />
			<path d="M60,82 L82,81" className="stroke-mute" />
			<circle cx="42" cy="29" r="2.5" className="fill-ink" />
			<circle cx="95" cy="27" r="2.5" className="fill-ink" />
			<circle cx="66" cy="68" r="2.5" className="fill-ink" />
		</svg>
	);
}
