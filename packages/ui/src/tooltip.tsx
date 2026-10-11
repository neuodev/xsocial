import { Tooltip as Base } from "@base-ui/react/tooltip";
import type { ReactElement } from "react";

// A small ink label above an element, shown on hover or keyboard focus, naming what it does
// and, with `hint`, what happens when it is used:
//
//          ┌───────────────────────────────┐
//          │ Post now                      │
//          │ Publishes it on LinkedIn at   │
//          │ once, skipping the queue.     │
//          └───────────────┬───────────────┘
//                         [➤]
//
// Base UI runs the behaviour: the delay, the position (flipped when there is no room above),
// and the `aria-describedby` that reads it to screen readers. `children` is the one element it
// describes, such as a button, which receives the trigger's props.
export function Tooltip({
	label,
	hint,
	children,
}: {
	label: string;
	hint?: string;
	children: ReactElement;
}) {
	return (
		<Base.Root>
			<Base.Trigger render={children} delay={300} />
			<Base.Portal>
				<Base.Positioner sideOffset={8} className="z-50">
					<Base.Popup className="max-w-64 rounded-sm bg-primary px-2.5 py-1.5 text-on-primary shadow-whisper">
						<p className="text-label-sm">{label}</p>
						<Hint hint={hint} />
					</Base.Popup>
				</Base.Positioner>
			</Base.Portal>
		</Base.Root>
	);
}

function Hint({ hint }: { hint: string | undefined }) {
	if (hint === undefined) return null;
	return <p className="mt-0.5 text-body-sm opacity-80">{hint}</p>;
}
