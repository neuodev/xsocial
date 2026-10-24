import { cx } from "class-variance-authority";
import { useId } from "react";

// The X mark (brand/black/mark.svg) inline, in the current text colour, so it is always the
// brand's ink in either theme. Use this, never a hand-drawn copy. `className` sizes it; keep
// it at 12px or more.
export function Mark({ className }: { className: string }) {
	return (
		<svg
			xmlns="http://www.w3.org/2000/svg"
			viewBox="0 0 82.463 75.284"
			className={className}
			aria-hidden="true"
		>
			<path
				fill="currentColor"
				d="M10.768 0L36.231 37.642L10.768 75.284L0 68L20.536 37.642L0 7.284ZM71.695 0L46.232 37.642L71.695 75.284L82.463 68L61.927 37.642L82.463 7.284Z"
			/>
		</svg>
	);
}

// The mark as a ghost (brand/ghost.svg): its two chevrons drawn as a hairline outline only, fading
// out from 45% of its height down to nothing at its foot, for art behind something, such as the
// agent's box on a new chat. In the current text colour (`text-hairline` unless given: dark
// #2e2e2e, light #ebebeb), so it stays faint in either theme. `className` sizes it.
//
// The outline is each chevron's 56-wide stroke less its 53-wide one, 1.5 units a side: at 320px
// for the 348-unit box, about 1.4px. Its masks are named by `useId`, so two on a page never share
// one.
export function GhostMark({ className }: { className: string }) {
	// React's ids hold punctuation ("«r1»", ":r1:"), kept out of the `url(#…)` references.
	const id = `ghost-${useId().replace(/[^a-zA-Z0-9]/g, "")}`;
	const fade = `${id}-fade`;
	const faded = `${id}-faded`;
	const outline = `${id}-outline`;
	return (
		<svg
			xmlns="http://www.w3.org/2000/svg"
			viewBox="86 30 348 300"
			className={cx("text-hairline", className)}
			aria-hidden="true"
		>
			<defs>
				<linearGradient id={fade} x1="0" y1="0" x2="0" y2="1">
					<stop offset="0.45" stopColor="#fff" />
					<stop offset="1" stopColor="#fff" stopOpacity="0" />
				</linearGradient>
				<mask id={faded} maskUnits="userSpaceOnUse" x="86" y="30" width="348" height="300">
					<rect x="86" y="30" width="348" height="300" fill={`url(#${fade})`} />
				</mask>
				<mask id={outline} maskUnits="userSpaceOnUse" x="86" y="30" width="348" height="300">
					<g fill="none" strokeLinecap="round" strokeLinejoin="round">
						<path d={LEFT} stroke="#fff" strokeWidth="56" />
						<path d={LEFT} stroke="#000" strokeWidth="53" />
						<path d={RIGHT} stroke="#fff" strokeWidth="56" />
						<path d={RIGHT} stroke="#000" strokeWidth="53" />
					</g>
				</mask>
			</defs>
			<g mask={`url(#${faded})`}>
				<rect
					x="86"
					y="30"
					width="348"
					height="300"
					fill="currentColor"
					mask={`url(#${outline})`}
				/>
			</g>
		</svg>
	);
}

// The ghost's chevrons, as strokes along their middles: the left one straight, the right one
// curving into its point.
const LEFT = "M122,66 L226,180 L122,294";
const RIGHT = "M398,66 Q322,156 294,180 Q322,204 398,294";

// The mark beside the name, for the header.
export function Logo() {
	return (
		<span className="flex items-center gap-2 text-ink">
			<Mark className="h-4 w-auto" />
			<span className="text-heading-md">Xsocial</span>
		</span>
	);
}
