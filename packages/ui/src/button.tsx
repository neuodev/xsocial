import { cva, type VariantProps } from "class-variance-authority";
import { LoaderCircle } from "lucide-react";
import type { ButtonHTMLAttributes, ReactNode } from "react";

import { Tooltip } from "@/tooltip";

// DESIGN.md's app buttons, as pills: Xsocial makes every button fully rounded (DESIGN.md notes
// it departs from Vercel's 6px squares there).
//
// A pill's ends take some of its width, so it gets a little more side padding than a square.
// The side an icon opens or closes it on gets 4px less: an icon's stroke sits inside its box, so
// the same padding would look wider there than beside the text ("← Leads", "🗑 Remove 3").
//
// `primary` is the black button-primary-sm, for the one main action on a screen; `ghost` the
// white, hairline-bordered button-ghost-sm, for everything else. DESIGN.md documents no hover
// states, so hover stays within its ink-and-grey ladder: the ink lightens a step, the white
// takes the faintest grey wash. A disabled button does not react.
const button = cva(
	"h-8 cursor-pointer rounded-full px-4 text-button-md transition-colors disabled:cursor-default has-[>svg:first-child]:ps-3 has-[>[data-lead]:first-child]:ps-3 has-[>svg:last-child]:pe-3",
	{
		variants: {
			variant: {
				primary: "bg-primary text-on-primary enabled:hover:bg-primary/85 disabled:bg-faint",
				ghost:
					"border border-hairline bg-canvas-elevated text-ink enabled:hover:bg-hairline-soft disabled:text-faint",
			},
		},
	},
);

type Props = ButtonHTMLAttributes<HTMLButtonElement> & {
	variant: NonNullable<VariantProps<typeof button>["variant"]>;
	// Waiting on what it sent (a sign-in, a save): it spins before its label, in its icon's
	// place, and takes no second press until the answer is back.
	busy?: boolean;
	// The icon before its label, drawn at 16px: a screen's primary action has one ("⇪ Publish").
	icon?: ReactNode;
};

// A button that only submits a form when asked to (`type="submit"`).
//
//   (Sign in)   →   (◌ Sign in)   while `busy`
//   (⇪ Publish) →   (◌ Publish)   while `busy`
export function Button({
	variant,
	className,
	type = "button",
	busy = false,
	icon,
	disabled,
	children,
	...props
}: Props) {
	return (
		<button
			type={type}
			aria-busy={busy}
			disabled={busy || disabled}
			className={button({ variant, className })}
			{...props}
		>
			<Lead busy={busy} icon={icon} />
			{children}
		</button>
	);
}

// What goes before the label: the spinner while busy, else the icon, if any. Inline, on the
// label's baseline, so it needs nothing of the button's own layout; as the first child (the
// spinner an svg, the icon's box marked `data-lead`), it takes the icon's narrower side padding
// (`button`).
function Lead({ busy, icon }: { busy: boolean; icon: ReactNode }) {
	if (busy) {
		return (
			<LoaderCircle aria-hidden="true" className="me-1.5 inline size-4 animate-spin align-[-3px]" />
		);
	}
	if (icon === undefined) return null;
	return (
		<span
			aria-hidden="true"
			data-lead=""
			className="me-1.5 inline-flex size-4 align-[-3px] [&>svg]:size-4"
		>
			{icon}
		</span>
	);
}

type IconProps = Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children" | "type" | "title"> & {
	// What it does, read to screen readers and shown in its tooltip, since the icon says it alone.
	label: string;
	// A line more in the tooltip on what happens when it is pressed, e.g. "Publishes it on
	// LinkedIn at once, skipping the queue."
	hint?: string;
	// The shortcut that does the same, shown after the label in its tooltip: ["⌘", "N"].
	keys?: readonly string[];
	icon: ReactNode;
	tone?: NonNullable<VariantProps<typeof iconButton>["tone"]>;
	size?: NonNullable<VariantProps<typeof iconButton>["size"]>;
};

// The icon button's classes (see `IconButton`). How it stands out is its tone. Every tone draws
// the same circle, with a 1px border (a transparent one when there is none to see), so buttons
// of mixed tones side by side are one size:
//
// | tone      | looks                                   | for                                   |
// | --------- | --------------------------------------- | ------------------------------------- |
// | `ghost`   | the icon alone, a wash on hover         | a lone secondary action               |
// | `outline` | a hairline circle                       | the quiet actions in a row of buttons |
// | `accent`  | ringed in the accent blue               | what is suggested or already done     |
//
// DESIGN.md keeps the accent blue for what is active. It has no primary tone: a screen's primary
// action is always the labelled primary `Button`, its icon before its label (AGENTS.md).
//
// Its size is `md`, a 32px circle around a 16px icon, beside buttons and pills; or `sm`, a 24px
// circle around a 14px icon, beside small text, such as on a card.
export const iconButton = cva(
	"flex shrink-0 cursor-pointer items-center justify-center rounded-full border transition-colors aria-disabled:cursor-default aria-disabled:opacity-50",
	{
		variants: {
			size: {
				md: "size-8 [&_svg]:size-4",
				sm: "size-6 [&_svg]:size-3.5",
			},
			tone: {
				ghost:
					"border-transparent text-mute hover:not-aria-disabled:bg-hairline-soft hover:not-aria-disabled:text-ink",
				outline:
					"border-hairline text-mute hover:not-aria-disabled:bg-hairline-soft hover:not-aria-disabled:text-ink",
				accent: "border-link text-link hover:not-aria-disabled:bg-link-soft",
			},
		},
		defaultVariants: { size: "md", tone: "ghost" },
	},
);

// DESIGN.md's circular icon button: a 32px circle around a 16px icon (24px around 14px at `sm`),
// whatever size the icon was drawn at, for an action that an icon names clearly, such as opening
// a post on LinkedIn. Hovering or focusing it shows a tooltip with its label and hint.
//
// A disabled one fades and ignores clicks, but is marked `aria-disabled` rather than `disabled`:
// a disabled button gets no hover, and its tooltip ("Reposted 2 hr ago") is still worth reading.
export function IconButton({
	label,
	hint,
	keys,
	icon,
	tone,
	size,
	disabled = false,
	onClick,
	className,
	...props
}: IconProps) {
	return (
		<Tooltip label={label} hint={hint} keys={keys}>
			<button
				type="button"
				aria-label={label}
				aria-disabled={disabled}
				className={iconButton({ tone, size, className })}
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

// One of a few icon buttons switching between views of the same thing (Write and Preview, List
// and Calendar), filled while its view is the one shown; each named in its tooltip.
//
//   (✎) (👁)        ← Write shown
export function ModeButton({
	active,
	...props
}: Omit<IconProps, "aria-pressed" | "className"> & { active: boolean }) {
	return (
		<IconButton
			aria-pressed={active}
			className="aria-pressed:bg-hairline aria-pressed:text-ink"
			{...props}
		/>
	);
}
