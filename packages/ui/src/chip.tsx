import { cva } from "class-variance-authority";

// A list view's tab, Linear-style: a small chip, rounded with DESIGN.md's 12px (`md`), filled
// while open, its count after its name in grey. For the tabs over a list in the window (Leads'
// tiers, Activity's levels), lighter than a pill, which stays for the extension's narrow panel.
//
//   [All 1,332]  Fresh 1,165   Active 162
export function Chip({
	label,
	count,
	active,
	onClick,
}: {
	label: string;
	// How many it holds; none while counting, or for a tab that counts nothing.
	count?: number | null;
	active: boolean;
	onClick: () => void;
}) {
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
