// Work's empty state's art: three issue rows on a card, each a status circle and its title's line,
// the top one done, the next under way, the last not started, as a list of work reads. Drawn in
// the panel's own colours (DESIGN.md's tokens, never hex), so it reads in light and dark alike,
// as the drafts' art (components/content/drafts/art.tsx):
//
// | part              | token                 |
// | ----------------- | --------------------- |
// | the card          | ink edge, soft fill   |
// | done, its line    | link; body            |
// | under way         | warning ring and half |
// | not started       | mute ring             |
// | the titles' lines | body, mute, faint     |
//
// The card is 64 × 56 at (4, 4), its rows 16 apart from y 18; drawn at 72 × 64.
export function IssuesArt() {
	return (
		<svg
			xmlns="http://www.w3.org/2000/svg"
			width="72"
			height="64"
			viewBox="0 0 72 64"
			fill="none"
			strokeWidth="1.5"
			strokeLinecap="round"
			aria-hidden="true"
		>
			<rect x="4" y="4" width="64" height="56" rx="7" className="fill-hairline-soft stroke-ink" />
			<circle cx="17" cy="18" r="4" className="fill-link" />
			<path d="M15.25 18.25 L16.5 19.5 L18.75 16.75" className="stroke-white" />
			<path d="M27 18 H56" className="stroke-body" />
			<circle cx="17" cy="32" r="4" className="stroke-warning" />
			<path d="M17 32 V29.5 A2.5 2.5 0 0 1 17 34.5 Z" className="fill-warning" />
			<path d="M27 32 H50" className="stroke-mute" />
			<circle cx="17" cy="46" r="4" className="stroke-mute" />
			<path d="M27 46 H44" className="stroke-faint" />
		</svg>
	);
}
