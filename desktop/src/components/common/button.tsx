import type { ButtonHTMLAttributes } from "react";

// DESIGN.md's app buttons: 6px squares, never pills (those are for marketing pages).
// `primary` is the black button-primary-sm, for the one main action on a screen; `ghost` the
// white, hairline-bordered button-ghost-sm, for everything else. DESIGN.md documents no hover
// states, so hover stays within its ink-and-grey ladder: the ink lightens a step, the white
// takes the faintest grey wash. A disabled button does not react.
const VARIANTS = {
	primary: "bg-primary text-on-primary enabled:hover:bg-primary/85 disabled:bg-faint",
	ghost:
		"border border-hairline bg-canvas-elevated text-ink enabled:hover:bg-hairline-soft disabled:text-faint",
};

type Props = ButtonHTMLAttributes<HTMLButtonElement> & { variant: keyof typeof VARIANTS };

const BASE = "h-8 rounded-sm px-3 text-button-md transition-colors";

// A button that only submits a form when asked to (`type="submit"`).
export function Button({ variant, className, type = "button", ...props }: Props) {
	const classes = [BASE, VARIANTS[variant], className].filter(Boolean).join(" ");
	return <button type={type} className={classes} {...props} />;
}
