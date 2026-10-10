// DESIGN.md's category tab: a full pill, black when selected, white with a hairline otherwise.
// For picking one of a few views of a list (a kind of activity, a status of proposals).
export function Pill({
	label,
	active,
	onClick,
}: {
	label: string;
	active: boolean;
	onClick: () => void;
}) {
	const colors = active
		? "border-primary bg-primary text-on-primary hover:bg-primary/85"
		: "border-hairline bg-canvas-elevated text-ink hover:bg-hairline-soft";
	return (
		<button
			type="button"
			aria-pressed={active}
			className={`h-8 rounded-full border px-4 text-button-md transition-colors ${colors}`}
			onClick={onClick}
		>
			{label}
		</button>
	);
}
