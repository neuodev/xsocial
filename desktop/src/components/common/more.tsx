import { Sentinel } from "@xsocial/ui";
import type { ReactNode } from "react";

// The end of a list paged by cursor (hooks/pages.ts): while there is a next page, the skeleton of
// what comes next, which asks for that page as it scrolls near; nothing after the last page.
// Keyed by the cursor, so it asks afresh for each page.
//
//   <More next={pages.next} onMore={more}><CardSkeleton /></More>
export function More({
	next,
	onMore,
	children,
}: {
	next: string | null;
	onMore: (from: string) => void;
	children: ReactNode;
}) {
	if (next === null) return null;
	return (
		<Sentinel key={next} onVisible={() => onMore(next)}>
			{children}
		</Sentinel>
	);
}
