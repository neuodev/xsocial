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

// What to do on a post, as a composer picks it (the desktop window's, the extension's card): the
// reaction to give, one of six or none (pressing the chosen one drops it), and the repost, on or
// off. The chosen ones take the accent.
//
//   (👍 🎉 🫶 ❤ [💡] 😄)  [⟳]
export function ReactionPicker({
	reaction,
	repost,
	onReaction,
	onRepost,
}: {
	reaction: Reaction | null;
	repost: boolean;
	onReaction: (reaction: Reaction | null) => void;
	onRepost: (repost: boolean) => void;
}) {
	return (
		<div className="flex flex-wrap items-center gap-2">
			<fieldset className="flex rounded-full border border-hairline">
				<legend className="sr-only">Reaction</legend>
				{REACTIONS.map((option) => (
					<ReactionOption
						key={option}
						reaction={option}
						chosen={reaction === option}
						onPick={() => onReaction(reaction === option ? null : option)}
					/>
				))}
			</fieldset>
			<IconButton
				label={repost ? "Reposts it" : "Repost too"}
				hint="Reposts the post to your network, with no text of your own. Press to switch."
				icon={<Repeat2 className={ICON} aria-hidden="true" />}
				tone={repost ? "accent" : "outline"}
				aria-pressed={repost}
				onClick={() => onRepost(!repost)}
			/>
		</div>
	);
}

function ReactionOption({
	reaction,
	chosen,
	onPick,
}: {
	reaction: Reaction;
	chosen: boolean;
	onPick: () => void;
}) {
	const { label, Icon } = REACTION_LOOKS[reaction];
	return (
		<IconButton
			label={chosen ? `Reacts with ${label}` : label}
			hint={chosen ? "Press again to send no reaction." : undefined}
			icon={<Icon className={ICON} aria-hidden="true" />}
			tone={chosen ? "accent" : "ghost"}
			aria-pressed={chosen}
			onClick={onPick}
		/>
	);
}
