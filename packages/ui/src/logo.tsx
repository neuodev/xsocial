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

// The logo, for the header: "xsocial" with the mark as its x (brand/black/horizontal.svg), as
// xhire's is drawn, inline in the current text colour. Its letters are Geist SemiBold, outlined,
// so it needs no font; screen readers read the name as people write it, "Xsocial".
//
// It is sized by heading-md's font size, so `--text-scale` scales it: its letters stand 100 units
// tall, Geist's 0.71em, so its 102.901-unit height is 102.901 × 0.0071 = 0.73em, 14.6px at 20px,
// the letters as tall as heading-md's own.
export function Logo() {
	return (
		<svg
			xmlns="http://www.w3.org/2000/svg"
			viewBox="0 0 443.409 102.901"
			role="img"
			aria-label="Xsocial"
			className="h-[0.73em] w-auto text-heading-md text-ink"
		>
			<path fill="currentColor" d={LOCKUP} />
		</svg>
	);
}

// The logo's outline (brand/README.md says how it is built): the mark's two chevrons, nearly
// touching to read as an x, then "social", 443.409 units wide in all.
const LOCKUP =
	"M14.329 24.605L40.711 63.605L14.329 102.606L0 92.912L19.825 63.605L0 34.299ZM70.093 24.605L43.711 63.605L70.093 102.606L84.422 92.912L64.598 63.605L84.422 34.299ZM122.986 102.901Q111.465 102.901 103.93 99.634Q96.394 96.366 92.493 90.634Q88.591 84.901 88.028 77.521L106.451 76.732Q107.465 82.591 111.226 85.873Q114.986 89.155 123.042 89.155Q129.352 89.155 132.718 87.084Q136.084 85.014 136.084 80.648Q136.084 78.084 134.887 76.394Q133.69 74.704 130.225 73.422Q126.761 72.141 120.056 70.958Q108.676 68.929 102.225 66.028Q95.775 63.127 93.155 58.76Q90.535 54.394 90.535 48.028Q90.535 37.465 98.634 30.887Q106.732 24.31 122.394 24.31Q133.268 24.31 140.211 27.732Q147.155 31.155 150.733 36.901Q154.31 42.648 154.902 49.605L136.648 50.45Q136.479 46.929 134.901 44.112Q133.324 41.296 130.225 39.676Q127.127 38.056 122.113 38.056Q115.719 38.056 112.451 40.62Q109.183 43.183 109.183 47.352Q109.183 50.394 110.493 52.352Q111.803 54.31 115.057 55.535Q118.31 56.76 123.887 57.662Q135.493 59.38 142.254 62.309Q149.014 65.239 151.874 69.676Q154.733 74.112 154.733 80.422Q154.733 91.211 146.099 97.056Q137.465 102.901 122.986 102.901ZM194.451 102.901Q183.324 102.901 174.986 98.056Q166.648 93.211 162.056 84.352Q157.465 75.493 157.465 63.605Q157.465 51.634 162.056 42.845Q166.648 34.056 174.986 29.183Q183.324 24.31 194.451 24.31Q205.578 24.31 213.873 29.183Q222.169 34.056 226.761 42.845Q231.352 51.634 231.352 63.605Q231.352 75.493 226.761 84.352Q222.169 93.211 213.873 98.056Q205.578 102.901 194.451 102.901ZM194.451 88.309Q203.155 88.309 207.93 81.788Q212.704 75.267 212.704 63.605Q212.704 52 207.93 45.451Q203.155 38.901 194.451 38.901Q185.747 38.901 180.93 45.451Q176.113 52 176.113 63.605Q176.113 75.267 180.93 81.788Q185.747 88.309 194.451 88.309ZM270.93 102.901Q259.718 102.901 251.423 98.056Q243.127 93.211 238.535 84.352Q233.944 75.493 233.944 63.605Q233.944 51.718 238.535 42.929Q243.127 34.141 251.423 29.225Q259.718 24.31 270.93 24.31Q280.479 24.31 287.986 27.676Q295.493 31.042 300.197 37.352Q304.902 43.662 306.057 52.648L287.408 53.605Q286.31 46.422 281.887 42.69Q277.465 38.958 270.93 38.958Q262.226 38.958 257.409 45.479Q252.592 52 252.592 63.605Q252.592 75.267 257.409 81.788Q262.226 88.309 270.93 88.309Q277.521 88.309 281.972 84.45Q286.422 80.591 287.408 72.647L306.057 73.493Q304.958 82.479 300.31 89.084Q295.662 95.69 288.155 99.295Q280.648 102.901 270.93 102.901ZM311.577 101.211V26H329.606V101.211ZM311.239 15.943V0H329.944V15.943ZM362.732 102.901Q351.014 102.901 343.817 97.493Q336.62 92.084 336.62 82.394Q336.62 72.591 342.676 67.126Q348.732 61.662 361.042 59.239L386.056 54.366Q386.056 46.338 382.38 42.31Q378.704 38.282 371.578 38.282Q365.014 38.282 361.268 41.282Q357.521 44.281 356.226 49.972L337.887 49.042Q340.056 37.183 348.803 30.746Q357.549 24.31 371.578 24.31Q387.634 24.31 395.859 32.38Q404.085 40.45 404.085 55.521V82.929Q404.085 85.915 405.113 87Q406.141 88.084 408.254 88.084H410.648V101.211Q409.803 101.465 407.916 101.648Q406.028 101.831 404.113 101.831Q399.437 101.831 395.789 100.296Q392.141 98.76 390.113 95.084Q388.085 91.408 388.085 84.929L389.718 86Q388.507 90.957 384.817 94.803Q381.127 98.648 375.465 100.774Q369.803 102.901 362.732 102.901ZM366.451 89.774Q372.451 89.774 376.831 87.422Q381.211 85.07 383.634 80.802Q386.056 76.535 386.056 70.845V66.62L366.564 70.563Q360.592 71.746 357.93 74.239Q355.268 76.732 355.268 80.704Q355.268 85.014 358.183 87.394Q361.099 89.774 366.451 89.774ZM432.282 101.211Q424 101.211 419.127 96.986Q414.253 92.76 414.253 83.408V1.211H432.282V81.577Q432.282 84.507 433.733 85.873Q435.183 87.239 437.888 87.239H443.409V101.211Z";
