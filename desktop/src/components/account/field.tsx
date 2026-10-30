import { type InputHTMLAttributes, useId } from "react";

import { PasswordInput } from "@/components/common/password";

type Props = Omit<InputHTMLAttributes<HTMLInputElement>, "onChange" | "className" | "id"> & {
	label: string;
	value: string;
	onChange(value: string): void;
	// Set in Geist Mono, for a code to copy exactly.
	mono?: boolean;
};

// DESIGN.md's text-input. Focused, its hairline darkens to `mute`, as the window's other inputs'
// does (the leads' search), in place of the webview's own outline, a thick blurred ring.
const input =
	"h-8 rounded-sm border border-hairline bg-canvas-elevated px-3 text-body-md text-ink placeholder:text-faint focus:border-mute focus:outline-none";

// DESIGN.md's text-input under its label, for the account's forms. A password field has an eye
// at its end that shows what was typed (common/password.tsx):
//
//   Email
//   [jane@acme.com                      ]
//   Password
//   [••••••••••••                     👁]
export function Field({ label, ...props }: Props) {
	const id = useId();
	return (
		<div className="flex flex-col gap-1.5">
			<label htmlFor={id} className="text-label-sm text-ink">
				{label}
			</label>
			<Input id={id} {...props} />
		</div>
	);
}

function Input({ type, onChange, mono = false, ...props }: Omit<Props, "label"> & { id: string }) {
	if (type === "password")
		return <PasswordInput {...props} onChange={onChange} className={input} />;
	const font = mono ? "font-mono" : "";
	return (
		<input
			{...props}
			type={type}
			onChange={(event) => onChange(event.currentTarget.value)}
			className={`${input} ${font}`}
		/>
	);
}
