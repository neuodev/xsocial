import type { Stage } from "@xsocial/common";
import { cva } from "class-variance-authority";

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
 * Each stage's dot, one of DESIGN.md's tokens, as Linear's status icons carry their hue: grey
 * before anything, yellow and then orange as the lead warms, the accent once invited, blue once
 * connected, purple once messaged, green for a customer, and quiet greys for cold and abandoned.
 */
const stageDot = cva("size-2 shrink-0 rounded-full", {
	variants: {
		stage: {
			new: "bg-fg-quaternary",
			warming: "bg-modified",
			warm: "bg-warning",
			invited: "bg-accent",
			connected: "bg-link",
			messaged: "bg-pull-merged",
			converted: "bg-success",
			cold: "bg-mute",
			abandoned: "bg-faint",
		},
	},
});

/**
 * A lead's stage, as Linear's label chip: a hairline pill with the stage's dot and its name;
 * nothing for a lead whose stage was never decided.
 *
 *   warm → (• Warm)      connected → (• Connected)      null → nothing
 */
export function StagePill({ stage }: { stage: Stage | null }) {
	if (stage === null) return null;
	return (
		<span className="flex h-6 shrink-0 items-center gap-1.5 rounded-full border border-hairline px-2 text-body-sm text-body">
			<span aria-hidden="true" className={stageDot({ stage })} />
			{STAGE_NAMES[stage]}
		</span>
	);
}
