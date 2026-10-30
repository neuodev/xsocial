import { listen } from "@tauri-apps/api/event";
import { safeAsync } from "@xsocial/common";
import { useEffect, useState } from "react";

import { api, type Progress, ProgressSchema } from "@/api";

// How far the diff this desktop builds is (differ/progress.rs), as Claude works on it, for the
// pull request's page to show in its bar: the latest when the page opens (`diff_progress`), then
// each change as it happens (`diff-progress`, null once the build ends). Only this desktop knows:
// another desktop's build shows as who builds it.

// The event the differ tells each change on.
const PROGRESS = "diff-progress";

// The progress of diff `diff` while this desktop builds it; null otherwise (another diff, another
// desktop's, or none).
export function useProgress(diff: string | null): Progress | null {
	const [progress, setProgress] = useState<Progress | null>(null);

	// The latest at once, then each change; what isn't a progress (a newer app's) is left out.
	useEffect(() => {
		let showing = true;
		void safeAsync(() => api.diffProgress()).then((asked) => {
			if (showing && asked.succeeded()) setProgress(asked.unwrap());
		});
		const stop = listen<unknown>(PROGRESS, (event) => {
			const told = ProgressSchema.nullable().safeParse(event.payload);
			if (told.success) setProgress(told.data);
		});
		return () => {
			showing = false;
			void stop.then((unlisten) => unlisten());
		};
	}, []);

	if (progress === null || progress.diff !== diff) return null;
	return progress;
}

// What the bar says of a build's progress: its step, then the patches Claude read.
//
//   { step: "Ordering the files", read: 23, patches: 57 } → "Ordering the files · read 23 of 57"
//   { step: "Ordering the files", read: 0, patches: 57 }  → "Ordering the files"
//   { step: "", … }                                        → "Preparing"
export function progressLine(progress: Progress): string {
	const step = progress.step === "" ? "Preparing" : progress.step;
	if (progress.read === 0) return step;
	return `${step} · read ${progress.read} of ${progress.patches}`;
}
