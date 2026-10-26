import { cva } from "class-variance-authority";
import type { ReactNode } from "react";

import { Tooltip } from "@/tooltip";

// A list view's tab, Linear-style: a small chip, rounded with DESIGN.md's 12px (`md`), filled
// while open, its count after its name in grey. For the tabs over a list, in the window (Leads'
// tiers, Activity's levels) and the extension's panel alike. With an `icon`, the icon stands in
// for its name, which its tooltip and screen readers still say: for a narrow row.
//
//   [All 1,332]  Fresh 1,165   Active 162
//   [All 2]  High 0  Medium 2  Low 0 │ ⏰ 0  🗄 0        ← the panel's, Snoozed and Archived as icons
export function Chip({
	label,
	count,
	active,
	onClick,
	icon,
}: {
	label: string;
	// How many it holds; none while counting, or for a tab that counts nothing.
	count?: number | null;
	active: boolean;
	onClick: () => void;
	// Drawn in its name's place, at 14px; none to show the name.
	icon?: ReactNode;
}) {
	if (icon !== undefined) {
		return (
			<Tooltip label={label}>
				<button
					type="button"
					aria-pressed={active}
					aria-label={label}
					onClick={onClick}
					className={chip({ active, className: "[&_svg]:size-3.5" })}
				>
					{icon}
					<ChipCount count={count} />
				</button>
			</Tooltip>
		);
	}
	return (
		<button type="button" aria-pressed={active} onClick={onClick} className={chip({ active })}>
			{label}
			<ChipCount count={count} />
		</button>
	);
}

// The open tab filled with the hairline grey; a hovered one only washed, the soft grey at half
// strength, so the two never look alike: dark, #2e2e2e against about #181818 on the panel's
// #111111; light, #ebebeb against about #f9f9f9 on white.
const chip = cva(
	"flex h-7 cursor-pointer items-center gap-1.5 rounded-md px-2.5 text-label-sm transition-colors",
	{
		variants: {
			active: {
				true: "bg-hairline text-ink",
				false: "text-mute hover:bg-hairline-soft/50 hover:text-ink",
			},
		},
	},
);

// The count, its thousands grouped as the computer's locale does ("1,332"); nothing without one.
function ChipCount({ count }: { count: number | null | undefined }) {
	if (count === null || count === undefined) return null;
	return <span className="text-faint tabular-nums">{count.toLocaleString()}</span>;
}
