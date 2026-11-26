import type { Stage } from "@xsocial/common";
import { cva } from "class-variance-authority";
import { useId } from "react";

import { Tooltip } from "@/tooltip";

/**
 * Each stage's name as the window and the panel show it, in the cycle's order (docs/warm.md, §2).
 */
export const STAGE_NAMES: Record<Stage, string> = {
	new: "New",
	warming: "Warming",
	warm: "Warm",
	invited: "Invited",
	connected: "Connected",
	messaged: "Messaged",
	converted: "Converted",
	cold: "Cold",
	abandoned: "Abandoned",
};

/**
 * What Xsocial recommends to a lead's owner in each stage, in one line (docs/warm.md, §2).
 * Xsocial never connects or sends a message: the member does.
 */
export const STAGE_RECOMMENDATIONS: Record<Stage, string> = {
	new: "Engage with their next post",
	warming: "Keep engaging",
	warm: "Connect with them now",
	invited: "Keep engaging lightly; withdraw the invitation after 30 days",
	connected: "Send the first message",
	messaged: "Follow up in LinkedIn's messages",
	converted: "Keep engaging now and then: a customer",
	cold: "Keep engaging, last of all; they warm again if they answer",
	abandoned: "Nothing: unarchive them to start again",
};

/**
 * Each stage's colour, one of DESIGN.md's tokens, as Linear's status icons carry their hue: grey
 * before anything, yellow and then orange as the lead warms, the accent once invited, blue once
 * connected, purple once messaged, green for a customer, and quiet greys for cold and abandoned.
 * The icon draws in `currentColor`. It is 14px beside a list's row or a property, 12px inside a
 * 20px chip, as Linear's label chips, so it keeps clear of the chip's border.
 */
const stageIcon = cva("shrink-0", {
	variants: {
		size: { sm: "size-3", md: "size-3.5" },
		stage: {
			new: "text-fg-quaternary",
			warming: "text-modified",
			warm: "text-warning",
			invited: "text-accent",
			connected: "text-link",
			messaged: "text-pull-merged",
			converted: "text-success",
			cold: "text-mute",
			abandoned: "text-faint",
		},
	},
});

/** The stages a ring and its pie show, as the lead moves on toward a customer. */
type ProgressStage = "warming" | "warm" | "invited" | "connected" | "messaged";

/**
 * How full each such stage's pie is, in eighths of the circle: a quarter once warming, half once
 * warm, then an eighth more at each step to messaged, seven eighths; converted is the full disc.
 */
const STAGE_PROGRESS: Record<ProgressStage, number> = {
	warming: 2 / 8,
	warm: 4 / 8,
	invited: 5 / 8,
	connected: 6 / 8,
	messaged: 7 / 8,
};

/** The icon's centre and its pie's radius, in its 14 × 14 box, as Linear draws its statuses. */
const ICON_CENTRE = 7;
const PIE_RADIUS = 3.5;

/**
 * A lead's stage as Linear's issue status icon, 14px, in the stage's colour, filling as the lead
 * moves on: a dashed ring while new (Linear's Backlog); a ring with a pie growing a step at each
 * stage from warming to messaged (its In Progress); a full disc with a check once converted (its
 * Done); a grey disc with a cross once cold (its Canceled); a faint ring with a slash once
 * abandoned (its Duplicate). For a list's row before the name, a property's value, a chip.
 *
 *   ◌ new   ◔ warming   ◑ warm   ◕ invited · connected · messaged   ● converted   ⊗ cold   ⊘ abandoned
 */
export function StageIcon({ stage, size = "md" }: { stage: Stage; size?: "sm" | "md" }) {
	return (
		<svg viewBox="0 0 14 14" aria-hidden="true" className={stageIcon({ stage, size })}>
			<StageShape stage={stage} />
		</svg>
	);
}

/** The shapes of one stage's icon, drawn in `currentColor` (see `StageIcon`). */
function StageShape({ stage }: { stage: Stage }) {
	if (stage === "new") {
		return (
			<circle
				cx={ICON_CENTRE}
				cy={ICON_CENTRE}
				r="6"
				fill="none"
				stroke="currentColor"
				strokeWidth="1.5"
				strokeDasharray="1.4 1.74"
			/>
		);
	}
	if (stage === "converted") return <CutDisc cut="check" />;
	if (stage === "cold") return <CutDisc cut="cross" />;
	if (stage === "abandoned") {
		return (
			<>
				<StageRing />
				<path d="M4.5 9.5 L9.5 4.5" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
			</>
		);
	}
	return (
		<>
			<StageRing />
			<path d={drawPie(STAGE_PROGRESS[stage])} fill="currentColor" />
		</>
	);
}

/** The ring around a stage's icon: 12px across, a 1.5px stroke, as Linear's status ring. */
function StageRing() {
	return (
		<circle
			cx={ICON_CENTRE}
			cy={ICON_CENTRE}
			r="6"
			fill="none"
			stroke="currentColor"
			strokeWidth="1.5"
		/>
	);
}

/**
 * Draws the pie inside the ring, `fraction` of the circle from the top, clockwise, as an SVG path.
 *
 *   0.25 → "M7 7 L7 3.5 A3.5 3.5 0 0 1 10.5 7 Z", a quarter to the right
 *   0.75 → its arc the long way round (the large-arc flag 1)
 */
function drawPie(fraction: number): string {
	const angle = fraction * 2 * Math.PI;
	const endX = ICON_CENTRE + PIE_RADIUS * Math.sin(angle);
	const endY = ICON_CENTRE - PIE_RADIUS * Math.cos(angle);
	const largeArc = fraction > 0.5 ? 1 : 0;
	const top = ICON_CENTRE - PIE_RADIUS;
	return `M${ICON_CENTRE} ${ICON_CENTRE} L${ICON_CENTRE} ${top} A${PIE_RADIUS} ${PIE_RADIUS} 0 ${largeArc} 1 ${endX} ${endY} Z`;
}

/**
 * A full disc with a mark cut out of it, through to whatever is behind, as Linear's Done and
 * Canceled: a check once converted, a cross once cold.
 */
function CutDisc({ cut }: { cut: "check" | "cross" }) {
	const maskId = useId();
	return (
		<>
			<mask id={maskId}>
				<rect width="14" height="14" fill="white" />
				<CutMark cut={cut} />
			</mask>
			<circle
				cx={ICON_CENTRE}
				cy={ICON_CENTRE}
				r="7"
				fill="currentColor"
				mask={`url(#${maskId})`}
			/>
		</>
	);
}

/** The mark cut out of a disc, drawn in the mask's black: a check, or a cross. */
function CutMark({ cut }: { cut: "check" | "cross" }) {
	if (cut === "check") {
		return (
			<path
				d="M4.4 7.2 L6.2 9 L9.6 5.3"
				fill="none"
				stroke="black"
				strokeWidth="1.5"
				strokeLinecap="round"
				strokeLinejoin="round"
			/>
		);
	}
	return (
		<path
			d="M5 5 L9 9 M9 5 L5 9"
			fill="none"
			stroke="black"
			strokeWidth="1.5"
			strokeLinecap="round"
		/>
	);
}

/**
 * A lead's stage, as Linear's label chip: a hairline pill with the stage's icon and its name;
 * nothing for a lead whose stage was never decided.
 *
 *   warm → (◑ Warm)      connected → (◕ Connected)      null → nothing
 */
export function StagePill({ stage }: { stage: Stage | null }) {
	if (stage === null) return null;
	return (
		<span className="flex h-6 shrink-0 items-center gap-1.5 rounded-full border border-hairline px-2 text-body-sm text-body">
			<StageIcon stage={stage} />
			{STAGE_NAMES[stage]}
		</span>
	);
}

/**
 * A lead's stage icon alone in a list's row, before the name, as Linear shows an issue's status:
 * named in its tooltip; an empty slot of the same width for a lead never decided, so the names
 * still line up.
 *
 *   ◑ (MR) Mohamed Rashed …        ← warm
 *     (MK) Moemena M. Kamel …      ← not decided yet
 */
export function StageMark({ stage }: { stage: Stage | null }) {
	if (stage === null) return <span aria-hidden="true" className="size-3.5 shrink-0" />;
	return (
		<Tooltip label={`Stage: ${STAGE_NAMES[stage]}`}>
			<span className="flex shrink-0">
				<StageIcon stage={stage} />
			</span>
		</Tooltip>
	);
}
