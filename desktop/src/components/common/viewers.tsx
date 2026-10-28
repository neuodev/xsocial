import type { LiveItem, Presence } from "@xsocial/common";
import { Avatar, Tooltip } from "@xsocial/ui";

import { useViewers } from "@/live/presence";

// Who else has an item open right now (live/presence.ts), Linear's facepile: their discs in a
// row, overlapping, each on a ring of the surface under it so they read apart, as a draft's
// channels do (drafts/row.tsx); "+2" after the third. Each names its member on hover, "+2" the
// rest. Nothing when no one else has it open. On an item's page beside its actions, and on its
// row or card in a list, above what opens the row (a button stretched over it), so their names
// show on hover there too.
//
//   (J)(O)(S)+2     ← five members on it; hovered (O): "omar", "Has it open"
export function Viewers({
	item,
	size,
	surface = "canvas",
}: {
	item: LiveItem | null;
	size: "xs" | "sm";
	// What they stand on, for their rings: the page, or a card on it (an idea's).
	surface?: "canvas" | "card";
}) {
	const viewers = useViewers(item);
	if (viewers.length === 0) return null;
	const shown = viewers.slice(0, SHOWN);
	const ring = RINGS[surface];
	return (
		<span className="relative z-10 flex shrink-0 -space-x-1.5">
			{shown.map((viewer) => (
				<Disc key={viewer.member} viewer={viewer} size={size} ring={ring} />
			))}
			<More rest={viewers.slice(SHOWN)} size={size} ring={ring} />
			<span className="sr-only">{sentenceOf(viewers)}</span>
		</span>
	);
}

// How many discs show before "+n".
const SHOWN = 3;

// The ring round each disc, in the surface's colour.
const RINGS = { canvas: "ring-canvas", card: "ring-canvas-elevated" };

function Disc({ viewer, size, ring }: { viewer: Presence; size: "xs" | "sm"; ring: string }) {
	return (
		<Tooltip label={nameOf(viewer.email)} hint="Has it open">
			<span className={`rounded-full ring-2 ${ring}`}>
				<Avatar label={viewer.email} url={null} size={size} tint={viewer.member} />
			</span>
		</Tooltip>
	);
}

// "+2" past the third, naming them on hover; nothing for three or fewer.
function More({ rest, size, ring }: { rest: Presence[]; size: "xs" | "sm"; ring: string }) {
	if (rest.length === 0) return null;
	return (
		<Tooltip label={rest.map((viewer) => nameOf(viewer.email)).join(", ")} hint="Have it open">
			<span
				className={`flex items-center justify-center rounded-full bg-hairline-soft text-eyebrow text-mute ring-2 ${ring} ${MORE_SIZES[size]}`}
			>
				+{rest.length}
			</span>
		</Tooltip>
	);
}

// The "+n" disc's size, an avatar's own (@xsocial/ui's avatar.tsx).
const MORE_SIZES = { xs: "size-4 leading-none", sm: "size-6" };

// Who has it open, for screen readers, by their emails' names: "jane has it open", "jane and
// omar have it open", "jane, omar, sara and 2 more have it open".
export function sentenceOf(viewers: readonly { email: string }[]): string {
	const names = viewers.slice(0, SHOWN).map((viewer) => nameOf(viewer.email));
	const rest = viewers.length - names.length;
	if (rest > 0) return `${names.join(", ")} and ${rest} more have it open`;
	const last = names.at(-1);
	if (names.length <= 1 || last === undefined) return `${names.join("")} has it open`;
	return `${names.slice(0, -1).join(", ")} and ${last} have it open`;
}

// "jane" of jane@acme.dev.
function nameOf(email: string): string {
	const name = email.split("@").at(0);
	if (name === undefined || name === "") return email;
	return name;
}
