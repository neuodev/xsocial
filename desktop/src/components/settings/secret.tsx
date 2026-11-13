import { Button } from "@xsocial/ui";
import { type FormEvent, useState } from "react";

import { toastFailure } from "@/api";
import { PasswordInput } from "@/components/common/password";

type Props = {
	// What it is, for screen readers: "Apify API token".
	label: string;
	// The saved secret with its middle hidden ("apify_api_4b…NoP6", worked out natively: the
	// full secret never reaches the window); null when none is saved.
	hint: string | null;
	// An example of one, in the empty field.
	placeholder: string;
	save(value: string): Promise<unknown>;
	onSaved(): void;
};

// A saved secret (an API token or key): its hint with an Edit button, or the field for a new one
// while editing, or straight away when none is saved yet.
export function Secret({ label, hint, placeholder, save, onSaved }: Props) {
	const [editing, setEditing] = useState(false);
	const done = () => {
		setEditing(false);
		onSaved();
	};

	const form = { label, placeholder, save, onSaved: done };
	if (hint === null) return <SecretForm {...form} onCancel={null} />;
	if (editing) return <SecretForm {...form} onCancel={() => setEditing(false)} />;
	return (
		<div className="flex items-center gap-3">
			<code className="flex-1 rounded-sm bg-hairline-soft px-3 py-1.5 font-mono text-body-md text-ink">
				{hint}
			</code>
			<Button variant="ghost" onClick={() => setEditing(true)}>
				Edit
			</Button>
		</div>
	);
}

// The field for a new secret. `onCancel` is null when there is no saved one to go back to.
function SecretForm({
	label,
	placeholder,
	save,
	onSaved,
	onCancel,
}: Omit<Props, "hint"> & { onCancel: (() => void) | null }) {
	const [value, setValue] = useState("");

	async function submit(event: FormEvent) {
		event.preventDefault();
		const saved = await toastFailure(save(value));
		if (saved) onSaved();
	}

	return (
		<form onSubmit={submit} className="flex gap-3">
			<PasswordInput
				aria-label={label}
				autoComplete="off"
				value={value}
				onChange={setValue}
				placeholder={placeholder}
				className="h-8 rounded-sm border border-hairline bg-canvas-elevated px-3 font-mono text-body-md text-ink placeholder:text-faint"
			/>
			<Button variant="primary" type="submit" disabled={value.trim() === ""}>
				Save
			</Button>
			<CancelButton onCancel={onCancel} />
		</form>
	);
}

function CancelButton({ onCancel }: { onCancel: (() => void) | null }) {
	if (onCancel === null) return null;
	return (
		<Button variant="ghost" onClick={onCancel}>
			Cancel
		</Button>
	);
}
