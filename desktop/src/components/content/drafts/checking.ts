import { safeAsync } from "@xsocial/common";
import { useLatest } from "@xsocial/ui";
import { useEffect, useState } from "react";

import { api, type Checked, type ToCheck } from "@/api";
import { useSettled } from "@/hooks/settled";

// How long the writing must pause before the draft is checked again.
const CHECK_MS = 300;

// What checking a draft found: the limits it breaks and each platform's room for text (`checked`,
// null until the first answer), or why it couldn't be checked (a file Publora takes none of).
export type Checking = { checked: Checked | null; failed: string | null };

// A draft checked against its platforms' limits as it is written (`check_publication`), once the
// writing pauses: `asked`, what it is now, and `media`, the ids of the files a saved draft has,
// whose change checks it again too. The last answer stays shown while the next is asked, so the
// counts don't blink as you type.
//
//   typing "Hiring…" past 280 characters with X picked, then pausing 300 ms
//     → { problems: [{ platform: "twitter", says: "X takes 280 characters; this is 312" }], … }
export function useChecking(asked: ToCheck, media: string[]): Checking {
	const settled = useSettled(JSON.stringify({ asked, media }), CHECK_MS);
	const latest = useLatest(asked);
	const [checking, setChecking] = useState<Checking>({ checked: null, failed: null });

	// Each settled draft checked; an answer arriving after the next was asked is dropped.
	// biome-ignore lint/correctness/useExhaustiveDependencies: `settled` asks again.
	useEffect(() => {
		let live = true;
		safeAsync(() => api.checkPublication(latest.current)).then((result) => {
			if (!live) return;
			const error = result.error();
			if (error) setChecking({ checked: null, failed: error.message });
			else setChecking({ checked: result.unwrap(), failed: null });
		});
		return () => {
			live = false;
		};
	}, [settled, latest]);

	return checking;
}
