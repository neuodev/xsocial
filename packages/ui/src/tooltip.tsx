import { Tooltip as Base } from "@base-ui/react/tooltip";
import { cva } from "class-variance-authority";
import type { ReactElement } from "react";

// The card, at its widest a line or two for a label and hint, about twice that with a list.
const card = cva(
	"rounded-sm border border-hairline bg-canvas-elevated px-2.5 py-1.5 text-ink shadow-whisper",
	{ variants: { list: { false: "max-w-64", true: "max-w-96" } } },
);

// A small card above an element, shown on hover or keyboard focus, naming what it does and,
// with `hint`, what happens when it is used. It takes the theme's raised surface and hairline
// border, as a card does, rather than inverting (an ink tooltip turns near-white in dark mode):
//
//          ┌───────────────────────────────┐
//          │ Post now                      │
//          │ Publishes it on LinkedIn at   │
//          │ once, skipping the queue.     │
//          └───────────────┬───────────────┘
//                         [➤]
//
// With `points`, a list follows, for fine print that would crowd the screen if always shown, such
// as how a chart is counted; the card is wider then, to hold it:
//
//          ┌─────────────────────────────────────┐
//          │ How it's counted                    │
//          │ • Active means Xsocial collected …  │
//          │ • Xsocial checks every lead at …    │
//          └──────────────────┬──────────────────┘
//                            (i)
//
// With `keys`, the shortcut that does the same follows the label on its line, Linear-style, a
// keycap each:
//
//          ┌──────────────────────────┐
//          │ Ask Xsocial   [⌘] [J]    │
//          └────────────┬─────────────┘
//                   (↖ Agent)
//
// With `side` "right", it stands beside the element instead, for one in a narrow column, such
// as the collapsed sidebar's icons:
//
//   [▣] ┌──────────┐
//       │ Activity │
//       └──────────┘
//
// Base UI runs the behaviour: the delay, the position (flipped when there is no room above),
// and the `aria-describedby` that reads it to screen readers. `children` is the one element it
// describes, such as a button, which receives the trigger's props.
export function Tooltip({
	label,
	hint,
	points,
	keys,
	side = "top",
	children,
}: {
	label: string;
	hint?: string;
	points?: readonly string[];
	keys?: readonly string[];
	side?: "top" | "right";
	children: ReactElement;
}) {
	return (
		<Base.Root>
			<Base.Trigger render={children} delay={300} />
			<Base.Portal>
				<Base.Positioner side={side} sideOffset={8} className="z-[70]">
					<Base.Popup className={card({ list: points !== undefined })}>
						<p className="flex items-center gap-3 text-label-sm">
							{label}
							<Keys keys={keys} />
						</p>
						<Hint hint={hint} />
						<Points points={points} />
					</Base.Popup>
				</Base.Positioner>
			</Base.Portal>
		</Base.Root>
	);
}

// A shortcut's keys, each a keycap: a hairline box round it, in the muted grey, at least as wide
// as it is tall (20px), so "J" and "⌘" are square and "Ctrl" grows. Nothing without a shortcut.
function Keys({ keys }: { keys: readonly string[] | undefined }) {
	if (keys === undefined) return null;
	return (
		<span className="flex items-center gap-1">
			{keys.map((key) => (
				<kbd
					key={key}
					className="flex h-5 min-w-5 items-center justify-center rounded-sm border border-hairline px-1 font-sans text-body-sm text-mute"
				>
					{key}
				</kbd>
			))}
		</span>
	);
}

function Hint({ hint }: { hint: string | undefined }) {
	if (hint === undefined) return null;
	return <p className="mt-0.5 text-body-sm text-mute">{hint}</p>;
}

function Points({ points }: { points: readonly string[] | undefined }) {
	if (points === undefined) return null;
	return (
		<ul className="mt-1 flex list-disc flex-col gap-1 ps-4 pb-1 text-body-sm text-body">
			{points.map((point) => (
				<Point key={point} point={point} />
			))}
		</ul>
	);
}

function Point({ point }: { point: string }) {
	return <li>{point}</li>;
}
