import { cva } from "class-variance-authority";

// A pill, black when selected, white with a hairline otherwise.
const pill = cva(
	"flex h-8 items-center gap-1.5 rounded-full border px-4 text-button-md transition-colors",
	{
		variants: {
			active: {
				true: "border-primary bg-primary text-on-primary hover:bg-primary/85",
				false: "border-hairline bg-canvas-elevated text-ink hover:bg-hairline-soft",
			},
		},
	},
);

// DESIGN.md's category tab: a full pill, black when selected, white with a hairline otherwise.
// For picking one of a few views of a list (a kind of activity, a status of proposals). `count`,
// when given, follows the label in a quieter tone: "Queued 3".
export function Pill({
	label,
	active,
	count,
	onClick,
}: {
	label: string;
	active: boolean;
	count?: number;
	onClick: () => void;
}) {
	return (
		<button type="button" aria-pressed={active} className={pill({ active })} onClick={onClick}>
			{label}
			<PillCount count={count} />
		</button>
	);
}

// The pill's number, its thousands grouped as the computer's locale does ("1,332"), in its own
// colour at 60%, so it reads on the black selected pill and the white one alike; nothing when
// the pill counts nothing.
function PillCount({ count }: { count: number | undefined }) {
	if (count === undefined) return null;
	return <span className="tabular-nums opacity-60">{count.toLocaleString()}</span>;
}
