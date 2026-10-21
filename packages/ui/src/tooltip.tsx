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
// Base UI runs the behaviour: the delay, the position (flipped when there is no room above),
// and the `aria-describedby` that reads it to screen readers. `children` is the one element it
// describes, such as a button, which receives the trigger's props.
export function Tooltip({
	label,
	hint,
	points,
	children,
}: {
	label: string;
	hint?: string;
	points?: readonly string[];
	children: ReactElement;
}) {
	return (
		<Base.Root>
			<Base.Trigger render={children} delay={300} />
			<Base.Portal>
				<Base.Positioner sideOffset={8} className="z-50">
					<Base.Popup className={card({ list: points !== undefined })}>
						<p className="text-label-sm">{label}</p>
						<Hint hint={hint} />
						<Points points={points} />
					</Base.Popup>
				</Base.Positioner>
			</Base.Portal>
		</Base.Root>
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
