import type { ButtonHTMLAttributes, ReactNode } from "react";

import { Tooltip } from "@/tooltip";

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

type IconProps = Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children" | "type" | "title"> & {
	// What it does, read to screen readers and shown in its tooltip, since the icon says it alone.
	label: string;
	// A line more in the tooltip on what happens when it is pressed, e.g. "Publishes it on
	// LinkedIn at once, skipping the queue."
	hint?: string;
	icon: ReactNode;
	tone?: keyof typeof ICON_TONES;
};

// How an icon button stands out. Every tone draws the same 32px circle, with a 1px border (a
// transparent one when there is none to see), so buttons of mixed tones side by side are one
// size:
//
// | tone      | looks                                   | for                                   |
// | --------- | --------------------------------------- | ------------------------------------- |
// | `ghost`   | the icon alone, a wash on hover         | a lone secondary action               |
// | `outline` | a hairline circle                       | the quiet actions in a row of buttons |
// | `primary` | the ink circle, as the primary button   | the one main action                   |
// | `accent`  | ringed in the accent blue               | what is suggested or already done     |
//
// DESIGN.md keeps the accent blue for what is active.
const ICON_TONES = {
	ghost:
		"border-transparent text-mute hover:not-aria-disabled:bg-hairline-soft hover:not-aria-disabled:text-ink",
	outline:
		"border-hairline text-mute hover:not-aria-disabled:bg-hairline-soft hover:not-aria-disabled:text-ink",
	primary: "border-primary bg-primary text-on-primary hover:not-aria-disabled:bg-primary/85",
	accent: "border-link text-link hover:not-aria-disabled:bg-link-soft",
};

// DESIGN.md's circular icon button: a 32px circle around a 16px icon, whatever size the icon
// was drawn at, for an action that an icon names clearly, such as opening a post on LinkedIn.
// Hovering or focusing it shows a tooltip with its label and hint.
//
// A disabled one fades and ignores clicks, but is marked `aria-disabled` rather than `disabled`:
// a disabled button gets no hover, and its tooltip ("Reposted 2 hr ago") is still worth reading.
export function IconButton({
	label,
	hint,
	icon,
	tone = "ghost",
	disabled = false,
	onClick,
	className,
	...props
}: IconProps) {
	const classes = [
		"flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-full border transition-colors [&_svg]:size-4 aria-disabled:cursor-default aria-disabled:opacity-50",
		ICON_TONES[tone],
		className,
	]
		.filter(Boolean)
		.join(" ");
	return (
		<Tooltip label={label} hint={hint}>
			<button
				type="button"
				aria-label={label}
				aria-disabled={disabled}
				className={classes}
				onClick={(event) => {
					if (!disabled) onClick?.(event);
				}}
				{...props}
			>
				{icon}
			</button>
		</Tooltip>
	);
}
