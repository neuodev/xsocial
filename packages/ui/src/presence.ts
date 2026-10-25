import { type AnimationEvent, useState } from "react";

// Where something that opens and closes with an animation stands: `open` from the moment it
// opens (its opening animation playing as it mounts), `leaving` once it closes while its closing
// animation plays, and `gone` once that has played (`onLeft`, its `onAnimationEnd`), when it is
// taken off the screen. Reopened while leaving, it is open again, never taken away.
//
// | open  | before    | now       |
// | ----- | --------- | --------- |
// | true  | anything  | `open`    |
// | false | `open`    | `leaving` |
// | false | `leaving` | `leaving` | until its animation ends, then `gone`
// | false | `gone`    | `gone`    |
export type Presence = "open" | "leaving" | "gone";

export function usePresence(open: boolean): {
	presence: Presence;
	onLeft: (event: AnimationEvent) => void;
} {
	const [shown, setShown] = useState(open);

	// Opening shows it at once, in this same render (React's state adjusted while rendering), so
	// its opening animation starts on the first frame.
	if (open && !shown) setShown(true);

	// Its own animation ending, not one of something inside it (they bubble up), takes it away,
	// unless it reopened meanwhile.
	function onLeft(event: AnimationEvent) {
		if (event.target !== event.currentTarget) return;
		if (!open) setShown(false);
	}

	return { presence: presenceOf(open, open || shown), onLeft };
}

function presenceOf(open: boolean, shown: boolean): Presence {
	if (open) return "open";
	if (shown) return "leaving";
	return "gone";
}
