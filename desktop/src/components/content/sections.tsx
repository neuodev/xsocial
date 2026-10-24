import { Pill } from "@xsocial/ui";
import type { ReactNode } from "react";

// The Content screen's tabs, in order, each one of its parts (content.tsx). A part's tab comes
// with the stage that builds it (docs/content.md, §7): assets, drafts, what is scheduled, what
// was published and the insights join these as they are built.
export const SECTIONS = ["ideas", "refs", "channels"] as const;

export type Section = (typeof SECTIONS)[number];

const LABELS: Record<Section, string> = {
	ideas: "Ideas",
	refs: "Refs",
	channels: "Channels",
};

// The tabs, one pill each, the open one filled.
//
//   (Ideas) (Refs) (Channels)
export function SectionTabs({
	open,
	onOpen,
}: {
	open: Section;
	onOpen: (section: Section) => void;
}) {
	return (
		<nav aria-label="Content sections" className="flex flex-wrap gap-2">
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

// One tab's part, shown while it is open.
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
