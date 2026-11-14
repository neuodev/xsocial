import { cva, type VariantProps } from "class-variance-authority";
import { useState } from "react";

import { initials } from "@/initials";
import { tintOf } from "@/tint";

/**
 * The disc, picture or initials, by size: `lg` for the one person a screen is about, such as the
 * profile in the extension's panel (48px); `md` beside a name that heads a row or card (36px);
 * `sm` beside a name inside one, such as the author of the post a comment was made on (24px);
 * `xs` as small as an icon, in a list's row or a property (an issue's assignee, 16px), its one
 * letter at the eyebrow's size. By shape: `round` for a person, `square` for a company, its logo
 * rounded as Linear rounds a workspace's (DESIGN.md, Avatar).
 */
const disc = cva("shrink-0", {
	variants: {
		size: {
			lg: "size-12 text-label-sm",
			md: "size-9 text-label-sm",
			sm: "size-6 text-eyebrow",
			xs: "size-4 text-eyebrow leading-none",
		},
		shape: {
			round: "rounded-full",
			square: "rounded-sm",
		},
	},
	defaultVariants: { shape: "round" },
});

/** How big it is. */
type Size = NonNullable<VariantProps<typeof disc>["size"]>;

/** Whose it is: a person's round, a company's square. */
type Shape = NonNullable<VariantProps<typeof disc>["shape"]>;

type Props = {
	/** Its name, whose initials show without a picture. */
	label: string;
	/** Its picture; null for none. */
	url: string | null;
	size: Size;
	/** Round for a person (the default), square for a company. */
	shape?: Shape;
	/**
	 * Who it is, for the colour of their initials' disc (a member's id), so it stays theirs
	 * whatever their label; the label when not given.
	 */
	tint?: string;
};

/**
 * A person's round picture, or a company's square logo, or their initials on a coloured disc
 * when there is none or it fails to load (LinkedIn's picture links expire after a few weeks),
 * Linear's: the colour picked by who they are (tint.ts), the same on every screen. It is
 * decorative: the name always sits beside it, so screen readers skip it. No referrer is sent, so
 * LinkedIn's image host sees a plain anonymous request.
 *
 *   (JD)  Jane Doe        ← violet, every time
 *   (o)   omar            ← teal, `xs`: one letter
 *   [N]   Neuodev         ← `square`, a company
 */
export function Avatar({ label, url, size, shape, tint }: Props) {
	const [failed, setFailed] = useState<string | null>(null);

	if (url === null || failed === url) {
		return <Initials label={label} size={size} shape={shape} tint={tintKey(tint, label)} />;
	}
	return (
		<img
			src={url}
			alt=""
			referrerPolicy="no-referrer"
			onError={() => setFailed(url)}
			className={disc({
				size,
				shape,
				className: "border border-hairline bg-hairline-soft object-cover",
			})}
		/>
	);
}

/** What picks the disc's colour: who it is, when given; else the label. */
function tintKey(tint: string | undefined, label: string): string {
	if (tint === undefined) return label;
	return tint;
}

/** The initials on their coloured disc, for no picture or one that failed to load. */
function Initials({
	label,
	size,
	shape,
	tint,
}: {
	label: string;
	size: Size;
	shape: Shape | undefined;
	tint: string;
}) {
	return (
		<span
			aria-hidden="true"
			className={disc({
				size,
				shape,
				className: `flex items-center justify-center font-medium text-white ${tintOf(tint)}`,
			})}
		>
			<bdi>{lettersOf(label, size)}</bdi>
		</span>
	);
}

/** The letters on the disc: two ("JD"), or one on an `xs` disc, too small for two ("J"). */
function lettersOf(label: string, size: Size): string {
	const letters = initials(label);
	if (size !== "xs") return letters;
	return Array.from(letters).slice(0, 1).join("");
}
