import {
	AtSign,
	Compass,
	FilePen,
	FileText,
	Globe,
	Image,
	Lightbulb,
	type LucideIcon,
	Radio,
	Settings2,
	UserRound,
	Users,
} from "lucide-react";

import type { Reference } from "@/agent/reference";

// What each kind of reference shows as its icon; another kind, an "@".
const ICONS: Record<string, LucideIcon> = {
	idea: Lightbulb,
	publication: FilePen,
	page: Globe,
	file: FileText,
	lead: UserRound,
	asset: Image,
	channel: Radio,
	member: Users,
	setting: Settings2,
	strategy: Compass,
};

// A reference inside a message's text, Linear-style: a small raised chip in the run of the line,
// its kind's icon and its title on one line, cut with "…" past 16rem, the same in the box being
// written in and in the message once sent. As tall as the line (20px), so a line holding one
// stands no taller than the others.
//
//   Let's draft a post from [💡 Why we hire slowly] for Monday.
//
// `selected` while the caret has it in the box being written in (arrowed onto, or about to go
// with Backspace): its edge and fill in the link's colours, as the accent button's, so what one
// key would take off shows plainly.
export function ReferenceChip({
	reference,
	selected = false,
}: {
	reference: Reference;
	selected?: boolean;
}) {
	const Icon = iconOf(reference.kind);
	return (
		<span
			title={reference.title}
			className={`inline-flex h-5 max-w-64 items-center gap-1 rounded-sm border px-1 align-bottom text-body-sm text-ink ${chipLook(selected)}`}
		>
			<Icon aria-hidden="true" className="size-3.5 shrink-0 text-mute" />
			<bdi className="min-w-0 truncate">{reference.title}</bdi>
		</span>
	);
}

// The chip's edge and fill: the link's when selected; otherwise a hairline on the raised surface,
// its edge darker under the pointer.
function chipLook(selected: boolean): string {
	if (selected) return "border-link bg-link-soft";
	return "border-hairline bg-canvas-elevated hover:border-mute";
}

// A kind's icon: "idea" → 💡, "publication" → ✎, "page" → 🌐, "file" → 📄, "lead" → a person,
// "asset" → a picture, "channel" → a broadcast, "member" → people, "setting" → sliders,
// "strategy" → a compass; any other → @.
export function iconOf(kind: string): LucideIcon {
	const icon = ICONS[kind];
	if (icon === undefined) return AtSign;
	return icon;
}
