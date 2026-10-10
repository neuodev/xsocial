import { safeAsync } from "@xsocial/common";
import { type RefObject, useEffect, useState } from "react";

import { api } from "@/api";

// How much of a card must be on screen for it to count as seen: half of it.
const VISIBLE = 0.5;

// How long the first card seen waits for others before they are marked together: scrolling past
// ten cards is one update, not ten, so the tab's count changes once.
const BATCH_MS = 500;

// The cards seen since the last batch was sent, and the timer that sends the next one.
const waiting = new Set<string>();
let timer: ReturnType<typeof setTimeout> | null = null;

function queue(id: string) {
	waiting.add(id);
	if (timer !== null) return;
	timer = setTimeout(send, BATCH_MS);
}

// A batch that fails to send is not retried: those cards stay new, and count as seen the next
// time they are shown. Not worth a toast.
async function send() {
	const ids = [...waiting];
	waiting.clear();
	timer = null;
	await safeAsync(() => api.markSeen(ids));
}

// Whether an activity was new to the user when its card appeared, and marks it seen once half
// of the card has been on screen with the window visible. The answer holds while the card stays
// on screen, so its "New" mark does not vanish the moment it is seen: it is gone the next time
// the feed opens. A window hidden in the tray sees nothing; when it shows again, the cards in
// view are checked anew.
export function useSeen(
	ref: RefObject<HTMLElement | null>,
	activity: { id: string; seenAt: number | null },
) {
	const [isNew] = useState(activity.seenAt === null);
	const { id } = activity;

	useEffect(() => {
		const element = ref.current;
		if (!isNew || element === null) return;
		let seen = false;
		const observer = new IntersectionObserver(
			(entries) => {
				if (document.visibilityState !== "visible") return;
				if (!entries.some((entry) => entry.isIntersecting)) return;
				seen = true;
				queue(id);
				observer.disconnect();
			},
			{ threshold: VISIBLE },
		);
		// Observing again makes the observer report where the card is now.
		const recheck = () => {
			if (seen) return;
			observer.disconnect();
			observer.observe(element);
		};
		observer.observe(element);
		document.addEventListener("visibilitychange", recheck);
		return () => {
			observer.disconnect();
			document.removeEventListener("visibilitychange", recheck);
		};
	}, [ref, isNew, id]);

	return isNew;
}
