import {
	HandHeart,
	Heart,
	Laugh,
	Lightbulb,
	type LucideIcon,
	PartyPopper,
	ThumbsUp,
} from "lucide-react";

import type { Reaction } from "@/api";

// Each reaction as LinkedIn shows it: its name and an icon in its likeness. Shared by the buttons
// that react to a post and the counts under one.
export const REACTION_LOOKS: Record<Reaction, { label: string; Icon: LucideIcon }> = {
	like: { label: "Like", Icon: ThumbsUp },
	celebrate: { label: "Celebrate", Icon: PartyPopper },
	support: { label: "Support", Icon: HandHeart },
	love: { label: "Love", Icon: Heart },
	insightful: { label: "Insightful", Icon: Lightbulb },
	funny: { label: "Funny", Icon: Laugh },
};
