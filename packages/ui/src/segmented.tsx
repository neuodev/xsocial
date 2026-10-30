// A switch between a few ways of showing one thing, Linear's and Zed's segmented control: its
// options side by side in a quiet frame, the one shown on a raised wash, a press showing another
// at once. A code file's header switches between its patch and its picture with it.
//
//   ┌──────────────────┐
//   │ Raw │▌Rendered▐  │
//   └──────────────────┘
export function Segmented<T extends string>({
	label,
	options,
	value,
	onChange,
}: {
	// What it switches, for screen readers: "How web/logo.svg shows".
	label: string;
	options: readonly { value: T; label: string }[];
	value: T;
	onChange: (value: T) => void;
}) {
	return (
		<fieldset className="inline-flex h-6 shrink-0 items-center gap-0.5 rounded-code border border-code-edge p-0.5">
			<legend className="sr-only">{label}</legend>
			{options.map((option) => (
				<Option
					key={option.value}
					label={option.label}
					on={option.value === value}
					onPress={() => onChange(option.value)}
				/>
			))}
		</fieldset>
	);
}

// One option: its label, raised while it is the one shown.
function Option({ label, on, onPress }: { label: string; on: boolean; onPress: () => void }) {
	return (
		<button
			type="button"
			aria-pressed={on}
			onClick={onPress}
			className="h-full rounded-code px-2 text-fg-tertiary text-meta transition-colors hover:text-fg-secondary aria-pressed:bg-menu-highlight aria-pressed:text-fg-primary"
		>
			{label}
		</button>
	);
}
