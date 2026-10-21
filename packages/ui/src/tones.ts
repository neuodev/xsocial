// The colours a chart draws with, as DESIGN.md's tokens, shared by `Chart`, `Donut`, `Bars` and
// `Flow` so the same tone means the same colour on every chart:
// - `link`: the subject, what the chart is about (DESIGN.md: blue is the positive, active signal);
// - `mute`: the rest, or something to compare with;
// - `faint`: what amounts to nothing, a step quieter than `mute`;
// - `warning` and `error`: outcomes to notice.
export type Tone = "link" | "mute" | "faint" | "warning" | "error";

// Each tone as the theme's CSS variable, for what Recharts draws, so a chart follows light and
// dark mode.
export const COLORS: Record<Tone, string> = {
	link: "var(--color-link)",
	mute: "var(--color-mute)",
	faint: "var(--color-faint)",
	warning: "var(--color-warning)",
	error: "var(--color-error)",
};

// Each tone as a Tailwind background, for the dots in legends and hover cards.
export const DOTS: Record<Tone, string> = {
	link: "bg-link",
	mute: "bg-mute",
	faint: "bg-faint",
	warning: "bg-warning",
	error: "bg-error",
};
