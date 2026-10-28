import type { LiveItem, Presence } from "@xsocial/common";
import { Avatar, Tooltip } from "@xsocial/ui";

import { useViewers } from "@/live/presence";

// Who else has an item open right now (live/presence.ts), as their discs in a row, each on a
// ring of the page's colour so they read apart where they overlap, as a draft's channels do
// (drafts/row.tsx); "+2" after the third. Hovered, their names. Nothing when no one else has
// it open. On an item's page beside its actions, and on its row or card in a list, above what
// opens the row (a button stretched over it), so their names show on hover there too.
//
//   (J)(O)(S)+2     ← five members on it; hovered: "jane, omar, sara and 2 more have it open"
export function Viewers({ item, size }: { item: LiveItem | null; size: "xs" | "sm" }) {
	const viewers = useViewers(item);
	if (viewers.length === 0) return null;
	const shown = viewers.slice(0, SHOWN);
	return (
		<Tooltip label={sentenceOf(viewers)}>
			<span className="relative z-10 flex shrink-0 -space-x-1.5">
				{shown.map((viewer) => (
					<Disc key={viewer.member} viewer={viewer} size={size} />
				))}
				<More count={viewers.length - shown.length} size={size} />
			</span>
		</Tooltip>
	);
}

// How many discs show before "+n".
const SHOWN = 3;

function Disc({ viewer, size }: { viewer: Presence; size: "xs" | "sm" }) {
	return (
		<span className="rounded-full ring-2 ring-canvas">
			<Avatar label={viewer.email} url={null} size={size} tint={viewer.member} />
		</span>
	);
}

// "+2" past the third; nothing for three or fewer.
function More({ count, size }: { count: number; size: "xs" | "sm" }) {
	if (count <= 0) return null;
	return (
		<span
			className={`flex items-center justify-center rounded-full bg-hairline-soft text-eyebrow text-mute ring-2 ring-canvas ${MORE_SIZES[size]}`}
		>
			+{count}
		</span>
	);
}

// The "+n" disc's size, an avatar's own (@xsocial/ui's avatar.tsx).
const MORE_SIZES = { xs: "size-4 leading-none", sm: "size-6" };

// Who has it open, by their emails' names: "jane has it open", "jane and omar have it open",
// "jane, omar, sara and 2 more have it open".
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
