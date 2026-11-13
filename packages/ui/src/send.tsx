import { cva } from "class-variance-authority";
import { ArrowUp, LoaderCircle } from "lucide-react";

// The round arrow that sends what a box holds, at its foot: the agent's message, an issue's
// comment. Its form submits on it, so a box's own shortcut (Enter, ⌘↵) and the press go one way.
// Small, Linear's: a 24px circle around a 14px arrow, filled, no edge.
//
//   (↑)  ink, something to send     (↑)  the hairline grey, a faint arrow: nothing yet (`disabled`)
//   (◌)  while it is on its way (`busy`): the spinner, held, as a `Button` waiting on its submit
//        is (DESIGN.md: the one spinner)
export function SendButton({
	label,
	hint,
	disabled,
	busy,
}: {
	// What a screen reader calls it: "Send", "Comment"; "Sending" while `busy`.
	label: string;
	// Shown on hover, with its shortcut: "Send (Enter)", "Comment (⌘↵)".
	hint: string;
	disabled: boolean;
	busy: boolean;
}) {
	return (
		<button
			type="submit"
			aria-label={labelOf(label, busy)}
			aria-busy={busy}
			title={hint}
			disabled={disabled || busy}
			className={send({ disabled: disabled || busy })}
		>
			<SendIcon busy={busy} />
		</button>
	);
}

// The arrow's look: the accent (DESIGN.md §7, Send) when there is something to send, the hairline
// grey otherwise (visible on
// a box's own lifted grey, where the soft grey would vanish).
const send = cva(
	"flex size-6 shrink-0 items-center justify-center rounded-full transition-colors",
	{
		variants: {
			disabled: {
				true: "bg-hairline text-faint",
				false: "cursor-pointer bg-accent text-on-accent hover:bg-accent/85",
			},
		},
	},
);

// "Comment", or "Sending" while it is on its way.
function labelOf(label: string, busy: boolean): string {
	if (busy) return "Sending";
	return label;
}

function SendIcon({ busy }: { busy: boolean }) {
	if (busy) return <LoaderCircle aria-hidden="true" className="size-3.5 animate-spin" />;
	return <ArrowUp aria-hidden="true" className="size-3.5" />;
}
