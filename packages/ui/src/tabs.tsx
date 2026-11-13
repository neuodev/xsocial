import { cva } from "class-variance-authority";

// One tab: what it shows, its name, and how many it holds (none for a tab that counts nothing,
// or while counting).
export type TabItem<T extends string> = { value: T; label: string; count: number | null };

// A page's views as Linear's view tabs, at the start of the toolbar under the panel's bar: 28px
// pills (DESIGN.md: tabs are 28px high and fully round), each edged with the hairline, the open
// one filled a grey step darker than a hovered one, so the two never look alike; a count after a
// name in grey.
//
//   (To review 3) ( Writing 1 ) ( Feed )
//    ▔▔▔▔▔▔▔▔▔▔▔  ← filled: open
//
// For switching between views of the same things; what only narrows the view open (a level, a
// kind) is a filter, behind the toolbar's filter button (filter.tsx), never another row of tabs.
export function Tabs<T extends string>({
	label,
	tabs,
	open,
	onOpen,
}: {
	// What the tabs switch, for screen readers: "Activities' views".
	label: string;
	tabs: readonly TabItem<T>[];
	// The tab open; none while a filter shows something no tab holds (archived leads).
	open: T | null;
	onOpen: (value: T) => void;
}) {
	return (
		<nav aria-label={label} className="flex items-center gap-1">
			{tabs.map((tab) => (
				<Tab key={tab.value} tab={tab} open={tab.value === open} onOpen={() => onOpen(tab.value)} />
			))}
		</nav>
	);
}

function Tab<T extends string>({
	tab,
	open,
	onOpen,
}: {
	tab: TabItem<T>;
	open: boolean;
	onOpen: () => void;
}) {
	const current = open ? "page" : undefined;
	return (
		<button type="button" aria-current={current} onClick={onOpen} className={look({ open })}>
			{tab.label}
			<Count count={tab.count} />
		</button>
	);
}

// The open tab filled with the hairline grey, ink on it; another clear, in grey, washed with the
// soft grey and inked on hover.
const look = cva(
	"flex h-7 shrink-0 cursor-pointer items-center gap-1.5 rounded-full border border-hairline px-3 text-label-sm transition-colors select-none",
	{
		variants: {
			open: {
				true: "bg-hairline text-ink",
				false: "text-mute hover:bg-hairline-soft hover:text-ink",
			},
		},
	},
);

// A tab's count, its thousands grouped as the computer's locale does ("1,332"); nothing without
// one, nor at zero, where a number would only add noise.
function Count({ count }: { count: number | null }) {
	if (count === null || count === 0) return null;
	return <span className="text-faint tabular-nums">{count.toLocaleString()}</span>;
}
