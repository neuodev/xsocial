import type { ReactNode } from "react";

// The Settings screen's pages, in order, each a group of its cards (settings.tsx), nested under
// it in the sidebar (navigation.ts).
export const SECTIONS = [
	"account",
	"org",
	"advocates",
	"collection",
	"publishing",
	"publora",
	"ai",
	"skills",
	"github",
	"app",
] as const;

export type Section = (typeof SECTIONS)[number];

// One page's cards, shown while it is open.
export function Section({
	section,
	open,
	children,
}: {
	section: Section;
	open: Section;
	children: ReactNode;
}) {
	if (section !== open) return null;
	return <>{children}</>;
}
