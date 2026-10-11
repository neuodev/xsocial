import type { ButtonHTMLAttributes, ReactNode } from "react";

// DESIGN.md's app buttons, as pills: Xsocial makes every button fully rounded (DESIGN.md notes
// it departs from Vercel's 6px squares there).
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

// A pill's ends take some of its width, so it gets a little more side padding than a square.
const BASE =
	"h-8 cursor-pointer rounded-full px-4 text-button-md transition-colors disabled:cursor-default";

// A button that only submits a form when asked to (`type="submit"`).
export function Button({ variant, className, type = "button", ...props }: Props) {
	const classes = [BASE, VARIANTS[variant], className].filter(Boolean).join(" ");
	return <button type={type} className={classes} {...props} />;
}

type IconProps = Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children" | "type"> & {
	// What it does, read to screen readers and shown as a tooltip, since the icon says it alone.
	label: string;
	icon: ReactNode;
	tone?: keyof typeof ICON_TONES;
};

// How an icon button stands out: `ghost`, the quiet default; `primary`, the ink circle of the one
// main action, as the primary button; `accent`, ringed in the accent blue DESIGN.md keeps for
// what is active, for an action that is suggested or already done.
const ICON_TONES = {
	ghost: "text-mute enabled:hover:bg-hairline-soft enabled:hover:text-ink",
	primary: "bg-primary text-on-primary enabled:hover:bg-primary/85",
	accent: "text-link ring-1 ring-link enabled:hover:bg-link-soft",
};

// DESIGN.md's circular icon button: a 32px circle around a 16px icon, for an action that an
// icon names clearly, such as opening a post on LinkedIn. A disabled one fades and does not
// react.
export function IconButton({ label, icon, tone = "ghost", className, ...props }: IconProps) {
	const classes = [
		"flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-full transition-colors disabled:cursor-default disabled:opacity-50",
		ICON_TONES[tone],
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
