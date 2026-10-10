import type { ButtonHTMLAttributes, ReactNode } from "react";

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

type IconProps = Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children" | "type"> & {
	// What it does, read to screen readers and shown as a tooltip, since the icon says it alone.
	label: string;
	icon: ReactNode;
};

// DESIGN.md's circular icon button: a 32px ghost circle around a 16px icon, for a secondary
// action that an icon names clearly, such as opening a post on LinkedIn.
export function IconButton({ label, icon, className, ...props }: IconProps) {
	const classes = [
		"flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-full text-mute transition-colors hover:bg-hairline-soft hover:text-ink",
		className,
	]
		.filter(Boolean)
		.join(" ");
	return (
		<button type="button" aria-label={label} title={label} className={classes} {...props}>
			{icon}
		</button>
	);
}
