import { REACTIONS, type Reaction } from "@xsocial/common";
import {
	HandHeart,
	Heart,
	Laugh,
	Lightbulb,
	type LucideIcon,
	PartyPopper,
	Repeat2,
	ThumbsUp,
} from "lucide-react";

import { IconButton } from "@/button";

// Each of LinkedIn's reactions as LinkedIn shows it: its name and an icon in its likeness. Shared
// by the buttons that react to a post, the counts under one, and the suggestions to react.
export const REACTION_LOOKS: Record<Reaction, { label: string; Icon: LucideIcon }> = {
	like: { label: "Like", Icon: ThumbsUp },
	celebrate: { label: "Celebrate", Icon: PartyPopper },
	support: { label: "Support", Icon: HandHeart },
	love: { label: "Love", Icon: Heart },
	insightful: { label: "Insightful", Icon: Lightbulb },
	funny: { label: "Funny", Icon: Laugh },
};

const ICON = "size-4";

// How a picker is drawn, by where it sits:
//
// | look    | draws                                                  | in                         |
// | ------- | ------------------------------------------------------ | -------------------------- |
// | `boxed` | 32px icons in a hairline ring, the repost ringed apart | the window's composer      |
// | `bare`  | 24px icons in a row, a hairline between the two parts  | a composer's toolbar, as   |
// |         |                                                        | the extension's card has   |
const LOOKS = {
	boxed: {
		row: "flex flex-wrap items-center gap-2",
		reactions: "flex rounded-full border border-hairline",
		size: "md",
		off: "outline",
	},
	bare: {
		row: "flex items-center gap-1",
		reactions: "flex",
		size: "sm",
		off: "ghost",
	},
} as const;

// What to do on a post, as a composer picks it (the desktop window's, the extension's card): the
// reaction to give, one of six or none (pressing the chosen one drops it), and the repost, on or
// off. The chosen ones take the accent. `look` is how it is drawn (LOOKS).
//
//   boxed: (👍 🎉 🫶 ❤ [💡] 😄)  [⟳]
//   bare:   👍 🎉 🫶 ❤ [💡] 😄 │ ⟳
export function ReactionPicker({
	reaction,
	repost,
	onReaction,
	onRepost,
	look = "boxed",
}: {
	reaction: Reaction | null;
	repost: boolean;
	onReaction: (reaction: Reaction | null) => void;
	onRepost: (repost: boolean) => void;
	look?: keyof typeof LOOKS;
}) {
	const drawn = LOOKS[look];
	return (
		<div className={drawn.row}>
			<fieldset className={drawn.reactions}>
				<legend className="sr-only">Reaction</legend>
				{REACTIONS.map((option) => (
					<ReactionOption
						key={option}
						reaction={option}
						chosen={reaction === option}
						size={drawn.size}
						onPick={() => onReaction(reaction === option ? null : option)}
					/>
				))}
			</fieldset>
			<Divider look={look} />
			<IconButton
				label={repost ? "Reposts it" : "Repost too"}
				hint="Reposts the post to your network, with no text of your own. Press to switch."
				icon={<Repeat2 className={ICON} aria-hidden="true" />}
				tone={repost ? "accent" : drawn.off}
				size={drawn.size}
				aria-pressed={repost}
				onClick={() => onRepost(!repost)}
			/>
		</div>
	);
}

// The hairline between the reactions and the repost, in the bare look only: the boxed one rings
// each part instead.
function Divider({ look }: { look: keyof typeof LOOKS }) {
	if (look === "boxed") return null;
	return <span aria-hidden="true" className="mx-0.5 h-4 w-px bg-hairline" />;
}

function ReactionOption({
	reaction,
	chosen,
	size,
	onPick,
}: {
	reaction: Reaction;
	chosen: boolean;
	size: "md" | "sm";
	onPick: () => void;
}) {
	const { label, Icon } = REACTION_LOOKS[reaction];
	return (
		<IconButton
			label={chosen ? `Reacts with ${label}` : label}
			hint={chosen ? "Press again to send no reaction." : undefined}
			icon={<Icon className={ICON} aria-hidden="true" />}
			tone={chosen ? "accent" : "ghost"}
			size={size}
			aria-pressed={chosen}
			onClick={onPick}
		/>
	);
}
