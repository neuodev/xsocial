import type { ReactNode } from "react";

// Empty states' art drawn on an app's tile, a dashed tile behind it as where the next one will
// go: Channels' broadcast glyph, the scheduled's clock, Activity's coffee. Drawn in the panel's
// own colours (DESIGN.md's tokens, never hex), so it reads in light and dark alike, every line
// standing clear of the panel, brighter toward the glyph's middle, where the eye lands:
//
// | part                          | token                | dark on #111111   | light on #ffffff  |
// | ----------------------------- | -------------------- | ----------------- | ----------------- |
// | dashed back tile              | faint                | #6e6e6e           | #a1a1a1           |
// | front tile                    | mute edge, soft fill | #8f8f8f, #1f1f1f  | #8f8f8f, #f2f2f2  |
// | outer waves; the clock's face | body                 | #a1a1a1           | #4d4d4d           |
// | the clock's hour ticks; steam | mute                 | #8f8f8f           | #8f8f8f           |
// | inner waves, dot; the hands;  | ink                  | #ededed           | #171717           |
// | the cup and its handle        |                      |                   |                   |
//
// Never the hairline: #2e2e2e on #111111 all but disappears.

// Channels' empty state's art: the tile with a broadcast glyph, a dot and two waves either side.
export function TileArt() {
	return (
		<Tile>
			<path d="M50,42 Q40,60 50,78 M90,42 Q100,60 90,78" className="stroke-body" />
			<path d="M58,48 Q52,60 58,72 M82,48 Q88,60 82,72" className="stroke-ink" />
			<circle cx="70" cy="60" r="4" className="fill-ink" />
		</Tile>
	);
}

// The empty states' art of what is scheduled (Content › Scheduled; the Schedules screen's
// Queue, Published and Failed): the tile with a clock, its face, its four hour ticks, and its
// hands at a little past twelve.
export function ClockArt() {
	return (
		<Tile>
			<circle cx="70" cy="60" r="17" className="stroke-body" />
			<path d="M70,47 L70,49 M83,60 L81,60 M70,73 L70,71 M57,60 L59,60" className="stroke-mute" />
			<path d="M70,51 L70,60 L77,64" strokeWidth="2" className="stroke-ink" />
		</Tile>
	);
}

// The empty states' art of Activity (To review, Snoozed, Writing, the Feed: nothing to do, a
// break): the tile with a cup of coffee, its handle on the right, steam rising from it.
export function CoffeeArt() {
	return (
		<Tile>
			<path d="M55,54 L81,54 L79,73 Q78,78 73,78 L63,78 Q58,78 57,73 Z" className="stroke-ink" />
			<path d="M81,58 Q89,58 88,65 Q87,70 80,70" className="stroke-ink" />
			<path d="M63,47 Q60,43 64,39 M72,47 Q69,43 73,39" className="stroke-mute" />
		</Tile>
	);
}

// The tiles a glyph is drawn on, the glyph centred on (70, 60). The box is cropped to the
// tiles, so their left edge lines up with the title and text under them: the front tile spans
// x 34 to 106, y 24 to 96, the dashed one x 40 to 112, y 32 to 104; with the stroke's half
// width, the box is x 33 to 113, y 23 to 105, 80 × 82, drawn at the drafts' cards' scale (0.8):
// 64 × 66. Other screens draw their glyphs on it too (companies/art.tsx).
export function Tile({ children }: { children: ReactNode }) {
	return (
		<svg
			xmlns="http://www.w3.org/2000/svg"
			width="64"
			height="66"
			viewBox="33 23 80 82"
			fill="none"
			strokeWidth="1.5"
			strokeLinecap="round"
			strokeLinejoin="round"
			aria-hidden="true"
		>
			<rect
				x="40"
				y="32"
				width="72"
				height="72"
				rx="18"
				strokeDasharray="3 4"
				className="stroke-faint"
			/>
			<rect
				x="34"
				y="24"
				width="72"
				height="72"
				rx="18"
				className="fill-hairline-soft stroke-mute"
			/>
			{children}
		</svg>
	);
}
