import { Checkbox as Base } from "@base-ui/react/checkbox";
import { Check, Minus } from "lucide-react";

// A box to tick, DESIGN.md's checkbox (§7): 14px, rounded 3px, a 1px edge in the checkbox grey;
// ticked, the accent with a white check; partly ticked (some of what it stands for, as a folder
// whose files are partly viewed), the accent with a dash. Base UI runs the behaviour (a real
// checkbox role, its mixed state, the keyboard, focus); `label` names it for screen readers.
// Disabled (what the user may not change), it fades and ignores clicks, still showing its state.
//
//   ☐  ☑  ⊟
export function Checkbox({
	checked,
	partly = false,
	disabled = false,
	onChange,
	label,
}: {
	checked: boolean;
	// Some of what it stands for is ticked, not all: drawn with a dash, read as mixed.
	partly?: boolean;
	disabled?: boolean;
	onChange: (checked: boolean) => void;
	label: string;
}) {
	return (
		<Base.Root
			checked={checked}
			indeterminate={partly}
			disabled={disabled}
			onCheckedChange={(next) => onChange(next)}
			aria-label={label}
			onClick={(event) => event.stopPropagation()}
			className="flex size-3.5 shrink-0 items-center justify-center rounded-code border border-check-edge text-on-accent transition-colors duration-150 focus-visible:outline-1 focus-visible:outline-accent data-checked:border-accent data-indeterminate:border-accent data-checked:bg-accent data-indeterminate:bg-accent data-disabled:opacity-50"
		>
			<Base.Indicator keepMounted={false}>
				<Mark partly={partly} />
			</Base.Indicator>
		</Base.Root>
	);
}

// What a ticked box shows: a dash when only partly ticked, else a check.
function Mark({ partly }: { partly: boolean }) {
	if (partly) return <Minus aria-hidden="true" className="size-3" strokeWidth={3} />;
	return <Check aria-hidden="true" className="size-3" strokeWidth={3} />;
}
