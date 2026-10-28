import { RotateCw } from "lucide-react";

import { IconButton } from "@/button";
import { retryFailed } from "@/retry";

// Where content could not load: a quiet line in its place, Linear's, with a small ↻ after it to
// try again: an icon button, as every action but a page's one primary is (AGENTS.md), so it
// sits as well in a sidebar's card as across a page. Why it failed was reported by the source
// (a toast in the window, a notice in the panel), so it is not repeated here. ↻ asks every load
// that failed to load once more (retry.ts), which shows its skeleton meanwhile, then the
// content, or this line again.
//
//   Could not load the issues. ↻
export function Unavailable({ what }: { what: string }) {
	return (
		<div className="flex items-center justify-center gap-1 py-8">
			<p className="text-body-md text-mute">Could not load {what}.</p>
			<IconButton
				label="Try again"
				hint="Loads what failed once more"
				icon={<RotateCw aria-hidden="true" />}
				size="sm"
				onClick={retryFailed}
			/>
		</div>
	);
}
