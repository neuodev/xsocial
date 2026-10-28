import { RotateCw } from "lucide-react";

import { Button } from "@/button";
import { retryFailed } from "@/retry";

// Where content could not load: a quiet line in its place, and a press to try again. Why it
// failed was reported by the source (a toast in the window, a notice in the panel), so it is not
// repeated here. "Try again" asks every load that failed to load once more (retry.ts), which
// shows its skeleton meanwhile, then the content, or this line again.
//
//   Could not load the issues.
//         (↻ Try again)
export function Unavailable({ what }: { what: string }) {
	return (
		<div className="flex flex-col items-center gap-3 py-8">
			<p className="text-center text-body-md text-mute">Could not load {what}.</p>
			<Button variant="ghost" icon={<RotateCw aria-hidden="true" />} onClick={retryFailed}>
				Try again
			</Button>
		</div>
	);
}
