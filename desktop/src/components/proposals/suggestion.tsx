import { REACTION_LOOKS } from "@xsocial/ui";
import { Sparkles } from "lucide-react";

import type { Suggestion as SuggestionData } from "@/api";

// "✦ Xsocial suggests reacting with Like and reposting: Useful to your audience." above what the
// user composes; nothing for a reply or a proposal written before Xsocial suggested one.
export function Suggestion({ suggestion }: { suggestion: SuggestionData | null }) {
	if (suggestion === null) return null;
	return (
		<p className="flex items-start gap-2 text-body-sm text-mute">
			<Sparkles aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-link" />
			<span>
				<span className="text-ink">Xsocial suggests {suggested(suggestion)}</span>:{" "}
				{suggestion.reason}
			</span>
		</p>
	);
}

// What a suggestion reads as:
//
//   { reaction: "celebrate", action: "none" }  → "reacting with Celebrate"
//   { reaction: "like", action: "repost" }     → "reacting with Like and reposting"
//   { reaction: "like", action: "comment" }    → "reacting with Like and commenting"
function suggested(suggestion: SuggestionData): string {
	const reacting = `reacting with ${REACTION_LOOKS[suggestion.reaction].label}`;
	if (suggestion.action === "repost") return `${reacting} and reposting`;
	if (suggestion.action === "comment") return `${reacting} and commenting`;
	return reacting;
}
