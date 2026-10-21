import { type ReactNode, useEffect, useRef } from "react";

// How far ahead of the reader a list asks for its next page: within a screen of the end, so the
// rows are there before they scroll into view. It holds for a list in a page the window itself
// scrolls, as every screen is; inside a box that scrolls on its own, the browser clips to the
// box, and the next page is asked for only once the end is in view.
const AHEAD = "800px";

// Infinite scroll's trigger: placed at the end of a list loaded a page at a time, it calls
// `onVisible` once it comes within `AHEAD` of the window's view, and shows `children` (the next
// rows' skeleton) meanwhile. It calls once when mounted, if already that close, then each time
// it comes back. Key it by how many rows are loaded, so it starts afresh after each page and
// asks again when a page was too short to push it out of view:
//
//   <Sentinel key={leads.length} onVisible={loadMore}>
//     <RowsSkeleton />
//   </Sentinel>
export function Sentinel({ onVisible, children }: { onVisible: () => void; children: ReactNode }) {
	const element = useRef<HTMLDivElement>(null);

	// The latest `onVisible`, so the observer, made once, never calls a stale one.
	const latest = useRef(onVisible);
	useEffect(() => {
		latest.current = onVisible;
	});

	useEffect(() => {
		const target = element.current;
		if (target === null) return;
		const observer = new IntersectionObserver(
			(entries) => {
				if (entries.some((entry) => entry.isIntersecting)) latest.current();
			},
			{ rootMargin: `${AHEAD} 0px` },
		);
		observer.observe(target);
		return () => observer.disconnect();
	}, []);

	return <div ref={element}>{children}</div>;
}
