import { cva, type VariantProps } from "class-variance-authority";
import { Info, TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";

/**
 * A notice's 16px mark, in its tone's colour, the one hue on the card (DESIGN.md §14): info
 * the quiet grey, warning the deep amber, legible on both themes.
 */
const noticeIcon = cva("size-4", {
	variants: {
		tone: { info: "text-mute", warning: "text-warning-deep" },
	},
});

type Tone = NonNullable<VariantProps<typeof noticeIcon>["tone"]>;

/** How a screen reader reads each tone out: a warning at once, info when it is free. */
const ROLE_BY_TONE: Record<Tone, "alert" | "status"> = { info: "status", warning: "alert" };

/**
 * A card telling the user where things stand and what to do next, as Linear's toast reads
 * (DESIGN.md §7): a neutral raised card on its 0.5px ring, never washed in a colour; the tone's
 * mark, then the title and, quieter, the body; the one thing to do about it, when there is one,
 * at its end.
 *
 *   (⚠)  Can't reach the Xsocial app                          (Try again)
 *        The app quit or restarted. Open it, then try again.
 *   (ⓘ)  Nothing to review
 *        New posts and comments from your leads show here.
 *
 * The mark sits in a 20px line, the title's own height, so it stays level with the title
 * however long the body runs.
 */
export function Notice({
	tone,
	title,
	action,
	children,
}: {
	tone: Tone;
	title: string;
	/** The one thing to do about it (a small ghost `Button`), at the card's end. */
	action?: ReactNode;
	children: ReactNode;
}) {
	return (
		<div
			role={ROLE_BY_TONE[tone]}
			className="flex items-start gap-3 rounded-md bg-raised p-4 shadow-ring"
		>
			<span className="flex h-5 shrink-0 items-center">
				<NoticeIcon tone={tone} />
			</span>
			<div className="flex min-w-0 flex-1 flex-col gap-0.5">
				<p className="text-label-sm text-ink leading-5">{title}</p>
				<div className="text-body-md text-mute">{children}</div>
			</div>
			<NoticeAction action={action} />
		</div>
	);
}

/** The tone's mark: a circled "i" for info, a triangle for a warning. */
function NoticeIcon({ tone }: { tone: Tone }) {
	if (tone === "warning") {
		return <TriangleAlert aria-hidden="true" className={noticeIcon({ tone })} />;
	}
	return <Info aria-hidden="true" className={noticeIcon({ tone })} />;
}

/** The card's action, level with its title; nothing when it has none. */
function NoticeAction({ action }: { action: ReactNode }) {
	if (action === undefined) return null;
	return <div className="-my-1 shrink-0">{action}</div>;
}
