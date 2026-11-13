import { Switch as Base } from "@base-ui/react/switch";
import { cva } from "class-variance-authority";
import { useId } from "react";

// An on/off setting that applies at once, such as collecting comments: DESIGN.md's switch (§7),
// a pill track in the switch's off grey, the accent when on, its white knob sliding across. Base
// UI runs the behaviour (a real checkbox role, the keyboard, focus); `label` names it for screen
// readers when no visible <label> does.
//
// With `text`, it is shown after the switch as its <label>, tied to it by id, so pressing the
// words toggles it too, as Linear's "Create more" does, and screen readers read them as its name.
//
//   (   ● ) Create more      ← a press on either toggles it
//
// `size` is `md` (30×20, a 14px knob 3px in) on a page, or `sm` (22×14, a 10px knob 2px in) in a
// dialog's foot, as Linear's "Create more". The knob travels the track less its padding and
// itself: md 30 − 2 × 3 − 14 = 10px; sm 22 − 2 × 2 − 10 = 8px.
//
//   ( ●   )  off      (   ● )  on
export function Switch({
	checked,
	onChange,
	label,
	text,
	disabled,
	size = "md",
}: {
	checked: boolean;
	onChange: (checked: boolean) => void;
	label: string;
	// Words shown after it, pressed to toggle it too; none for a switch named elsewhere.
	text?: string;
	disabled?: boolean;
	size?: "md" | "sm";
}) {
	const id = useId();
	const root = (
		<Base.Root
			id={id}
			checked={checked}
			onCheckedChange={(next) => onChange(next)}
			disabled={disabled}
			aria-label={label}
			className={track({ size })}
		>
			<Base.Thumb className={knob({ size })} />
		</Base.Root>
	);
	if (text === undefined) return root;
	return (
		<span className="flex items-center gap-2">
			{root}
			<label htmlFor={id} className="cursor-pointer text-body-sm text-mute select-none">
				{text}
			</label>
		</span>
	);
}

const track = cva(
	"relative inline-flex shrink-0 cursor-pointer items-center rounded-full bg-switch-off transition-colors focus-visible:outline-1 focus-visible:outline-accent data-checked:bg-accent data-disabled:cursor-default data-disabled:opacity-50",
	{ variants: { size: { md: "h-5 w-7.5 p-0.75", sm: "h-3.5 w-5.5 p-0.5" } } },
);

const knob = cva("rounded-full bg-on-accent shadow-whisper transition-transform", {
	variants: {
		size: {
			md: "size-3.5 data-checked:translate-x-2.5",
			sm: "size-2.5 data-checked:translate-x-2",
		},
	},
});
