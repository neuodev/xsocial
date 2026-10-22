import { Eye, EyeOff } from "lucide-react";
import { type InputHTMLAttributes, useState } from "react";

type Props = Omit<InputHTMLAttributes<HTMLInputElement>, "onChange" | "type"> & {
	value: string;
	onChange(value: string): void;
};

// A field for something secret (a password, an API token), hidden until the eye at its end is
// pressed, and hidden again by pressing it once more:
//
//   [••••••••••••                     👁]   →   [correct horse battery           👁̸]
//
// `className` styles the input itself, as for any text-input; the eye sits inside its end.
export function PasswordInput({ onChange, className, ...input }: Props) {
	const [shown, setShown] = useState(false);
	const type = shown ? "text" : "password";
	return (
		<div className="relative flex-1">
			<input
				{...input}
				type={type}
				spellCheck={false}
				onChange={(event) => onChange(event.currentTarget.value)}
				className={`w-full pe-9 ${className}`}
			/>
			<button
				type="button"
				aria-label={shown ? "Hide it" : "Show it"}
				aria-pressed={shown}
				onClick={() => setShown(!shown)}
				className="absolute inset-y-0 end-1 my-auto flex size-7 cursor-pointer items-center justify-center rounded-full text-mute hover:bg-hairline-soft hover:text-ink [&_svg]:size-4"
			>
				<EyeIcon shown={shown} />
			</button>
		</div>
	);
}

// The eye while hidden, to show it; struck through while shown, to hide it.
function EyeIcon({ shown }: { shown: boolean }) {
	if (shown) return <EyeOff aria-hidden="true" />;
	return <Eye aria-hidden="true" />;
}
