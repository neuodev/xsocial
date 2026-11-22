import type { ReactNode } from "react";

/**
 * The Settings screen's pages, in order, each a group of its cards (settings.tsx), nested under
 * it in the sidebar (navigation.ts).
 */
export const SECTIONS = [
	"account",
	"org",
	"collection",
	"linkedin",
	"publishing",
	"publora",
	"ai",
	"skills",
	"github",
	"app",
] as const;

/** One of the Settings screen's pages: "account", "ai". */
export type Section = (typeof SECTIONS)[number];

/** One page's cards, shown while it is open; nothing while another is. */
export function Section({
	section,
	open,
	children,
}: {
	/** The page these cards make. */
	section: Section;
	/** The page open, under Settings in the sidebar. */
	open: Section;
	children: ReactNode;
}) {
	if (section !== open) return null;
	return <>{children}</>;
}
