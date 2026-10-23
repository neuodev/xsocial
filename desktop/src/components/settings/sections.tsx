import { Pill } from "@xsocial/ui";
import type { ReactNode } from "react";

// The Settings screen's tabs, in order, each a group of its cards (settings.tsx).
export const SECTIONS = ["account", "org", "collection", "publishing", "ai", "app"] as const;

export type Section = (typeof SECTIONS)[number];

const LABELS: Record<Section, string> = {
	account: "Account",
	org: "Org",
	collection: "Collection",
	publishing: "Publishing",
	ai: "AI",
	app: "App",
};

// The tabs, one pill each, the open one filled.
//
//   (Account) (Org) (Collection) (Publishing) (AI) (App)
export function SectionTabs({
	open,
	onOpen,
}: {
	open: Section;
	onOpen: (section: Section) => void;
}) {
	return (
		<nav aria-label="Settings sections" className="flex flex-wrap gap-2">
			{SECTIONS.map((section) => (
				<Pill
					key={section}
					label={LABELS[section]}
					active={section === open}
					onClick={() => onOpen(section)}
				/>
			))}
		</nav>
	);
}

// One tab's cards, shown while it is open.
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
