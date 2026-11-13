import type { LiveItem } from "@xsocial/common";
import { AgentIcon, Button, IconButton, Tooltip, useAgent } from "@xsocial/ui";
import { Check, HistoryIcon, LoaderCircle, ScrollText, Undo2, Upload } from "lucide-react";
import { type ReactElement, useState } from "react";

import { toastFailure } from "@/api";
import { Viewers } from "@/components/common/viewers";
import type { Drafting } from "@/components/content/strategy/drafting";
import { BarActions } from "@/components/frame";

// Which side peek is open over the Strategy page's pane: none, the brief, or the history.
export type Peek = "none" | "brief" | "history";

// What the bar shows of a strategy being drafted; null where it is only read.
export type BarDrafting = Pick<Drafting<unknown>, "saving" | "dirty" | "publish" | "discard">;

// The Strategy page's bar, as the draft composer's is: whether the draft is saved; setting the
// strategy up with the agent, where the user edits it; the brief and the history, as icons, where
// the strategy has them (another member's has neither: the brief is the user's, and only its
// member pages its history); then Discard and Publish, which keeps it as the next version, both
// disabled while what is edited is what is published. Each straight in the bar's row, 12px
// apart (frame.tsx): Publish, the primary action, labelled; the rest icons, named in their
// tooltips.
//
//   (O)  ✓  ✨  📜  🕘  ↶  (⇪ Publish)     ← (O): another editor with it open (`live`)
export function Bar({
	drafting,
	onPeek,
	setup,
	live,
}: {
	drafting: BarDrafting | null;
	onPeek: ((peek: Peek) => void) | null;
	setup: string | null;
	// The strategy's room, for who else edits it now; null where it is only read.
	live: LiveItem | null;
}) {
	return (
		<BarActions>
			<Viewers item={live} size="sm" />
			<Standing drafting={drafting} />
			<SetUp draft={setup} />
			<Peeks onPeek={onPeek} />
			<Publishing drafting={drafting} />
		</BarActions>
	);
}

// Whether the draft is saved: a spinner while it is being, a check once it is, nothing while
// what shows is what is published.
function Standing({ drafting }: { drafting: BarDrafting | null }) {
	if (drafting === null) return null;
	if (drafting.saving) {
		return (
			<StandingIcon
				says="Saving…"
				icon={<LoaderCircle aria-hidden="true" className="size-4 animate-spin" />}
			/>
		);
	}
	if (!drafting.dirty) return null;
	return (
		<StandingIcon
			says="Saved as a draft, not published yet"
			icon={<Check aria-hidden="true" className="size-4" />}
		/>
	);
}

// Saving or saved, as an icon in a slot the size of the bar's buttons, so the bar never shifts
// as one gives way to the other; what it says in its tooltip and to screen readers.
function StandingIcon({ says, icon }: { says: string; icon: ReactElement }) {
	return (
		<Tooltip label={says}>
			<span role="status" className="flex size-8 items-center justify-center text-faint">
				{icon}
				<span className="sr-only">{says}</span>
			</span>
		</Tooltip>
	);
}

// Opens the agent on a new chat with the draft to set the strategy up, for the user to send.
function SetUp({ draft }: { draft: string | null }) {
	const ask = useAgent();
	if (draft === null) return null;
	return (
		<IconButton
			label="Set up with Xsocial"
			hint="The agent reads what Xsocial knows, then goes through it with you a part at a time"
			icon={<AgentIcon />}
			onClick={() => ask({ draft, proposalId: null })}
		/>
	);
}

// The brief and the history, each straight in the bar's row, so every icon is as far from the
// next.
function Peeks({ onPeek }: { onPeek: ((peek: Peek) => void) | null }) {
	if (onPeek === null) return null;
	return (
		<>
			<IconButton
				label="See the brief"
				hint="What a writer reads for a post or a comment"
				icon={<ScrollText aria-hidden="true" />}
				onClick={() => onPeek("brief")}
			/>
			<IconButton
				label="History"
				hint="Every published version"
				icon={<HistoryIcon aria-hidden="true" />}
				onClick={() => onPeek("history")}
			/>
		</>
	);
}

// Discard and Publish, straight in the bar's row, wherever the strategy is edited: both there
// always, so the bar never shifts, and disabled while what is edited is what is published.
// Publish is the page's primary action, so the one labelled button, the primary pill, its
// spinner in place of its icon as it publishes; refused, with why in a toast, past the
// strategy's limits.
function Publishing({ drafting }: { drafting: BarDrafting | null }) {
	const [publishing, setPublishing] = useState(false);
	if (drafting === null) return null;
	return (
		<>
			<IconButton
				label="Discard changes"
				hint={discardHint(drafting.dirty)}
				icon={<Undo2 aria-hidden="true" />}
				disabled={!drafting.dirty}
				onClick={() => toastFailure(drafting.discard())}
			/>
			<Button
				variant="primary"
				icon={<Upload aria-hidden="true" />}
				busy={publishing}
				disabled={!drafting.dirty}
				onClick={async () => {
					setPublishing(true);
					await toastFailure(drafting.publish());
					setPublishing(false);
				}}
			>
				Publish
			</Button>
		</>
	);
}

// What Discard's tooltip says under its name: where it goes back to, or why there is nothing to.
function discardHint(dirty: boolean): string {
	if (!dirty) return "Nothing changed since the version published";
	return "Back to the version published";
}
