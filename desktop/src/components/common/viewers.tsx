import type { LiveItem, Presence } from "@xsocial/common";
import { Tooltip } from "@xsocial/ui";

import type { Member } from "@/api";
import { memberOf, nameOf } from "@/components/issues/people";
import { MemberAvatar } from "@/components/org/avatar";
import { useDirectory } from "@/components/org/directory";
import { useViewers } from "@/live/presence";

// Who else has an item open right now (live/presence.ts), Linear's facepile: their discs in a
// row, overlapping, each on a ring of the surface under it so they read apart, as a draft's
// channels do (drafts/row.tsx); "+2" after the third. Each names its member on hover, "+2" the
// rest. Nothing when no one else has it open. On an item's page beside its actions, and on its
// row or card in a list, above what opens the row (a button stretched over it), so their names
// show on hover there too. Presence names each by id; their name and picture are the org's
// members' (org/directory.ts), "someone" and a "?" until those load.
//
//   (J)(O)(S)+2     ← five members on it; hovered (O): "Omar Ali", "Has it open"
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
	const members = useDirectory();
	const viewers = seenBy(useViewers(item), members);
	if (viewers.length === 0) return null;
	const shown = viewers.slice(0, SHOWN);
	const ring = RINGS[surface];
	return (
		<span className="relative z-10 flex shrink-0 -space-x-1.5">
			{shown.map((viewer) => (
				<Disc key={viewer.id} viewer={viewer} size={size} ring={ring} />
			))}
			<More rest={viewers.slice(SHOWN)} size={size} ring={ring} />
			<span className="sr-only">{sentenceOf(viewers.map((viewer) => nameOf(viewer.member)))}</span>
		</span>
	);
}

// One who has it open: their id, as presence names them, and who that is among the members;
// null until the members load, or for one no longer among them.
type Seen = { id: string; member: Member | null };

// Each viewer, with who they are among `members`.
function seenBy(viewers: readonly Presence[], members: Member[]): Seen[] {
	return viewers.map((viewer) => ({ id: viewer.member, member: memberOf(members, viewer.member) }));
}

// How many discs show before "+n".
const SHOWN = 3;

// The ring round each disc, in the surface's colour.
const RINGS = { canvas: "ring-canvas", card: "ring-canvas-elevated" };

function Disc({ viewer, size, ring }: { viewer: Seen; size: "xs" | "sm"; ring: string }) {
	return (
		<Tooltip label={nameOf(viewer.member)} hint="Has it open">
			<span className={`rounded-full ring-2 ${ring}`}>
				<MemberAvatar member={viewer.member} size={size} />
			</span>
		</Tooltip>
	);
}

// "+2" past the third, naming them on hover; nothing for three or fewer.
function More({ rest, size, ring }: { rest: Seen[]; size: "xs" | "sm"; ring: string }) {
	if (rest.length === 0) return null;
	return (
		<Tooltip label={rest.map((viewer) => nameOf(viewer.member)).join(", ")} hint="Have it open">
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

// Who has it open, for screen readers, by their names: "Jane has it open", "Jane and Omar have it
// open", "Jane, Omar, Sara and 2 more have it open".
export function sentenceOf(names: readonly string[]): string {
	const shown = names.slice(0, SHOWN);
	const rest = names.length - shown.length;
	if (rest > 0) return `${shown.join(", ")} and ${rest} more have it open`;
	const last = shown.at(-1);
	if (shown.length <= 1 || last === undefined) return `${shown.join("")} has it open`;
	return `${shown.slice(0, -1).join(", ")} and ${last} have it open`;
}
