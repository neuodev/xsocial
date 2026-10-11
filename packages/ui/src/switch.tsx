import { Switch as Base } from "@base-ui/react/switch";

// An on/off setting that applies at once, such as collecting comments: a small pill track, ink
// when on and hairline grey when off, its thumb sliding across. Base UI runs the behaviour (a
// real checkbox role, the keyboard, focus); `label` names it for screen readers when no visible
// <label> does.
export function Switch({
	checked,
	onChange,
	label,
	disabled,
}: {
	checked: boolean;
	onChange: (checked: boolean) => void;
	label: string;
	disabled?: boolean;
}) {
	return (
		<Base.Root
			checked={checked}
			onCheckedChange={(next) => onChange(next)}
			disabled={disabled}
			aria-label={label}
			className="relative inline-flex h-5 w-9 shrink-0 items-center rounded-full bg-hairline p-0.5 transition-colors focus-visible:outline-2 focus-visible:outline-link data-checked:bg-primary data-disabled:opacity-50"
		>
			<Base.Thumb className="size-4 rounded-full bg-canvas-elevated shadow-whisper transition-transform data-checked:translate-x-4" />
		</Base.Root>
	);
}
