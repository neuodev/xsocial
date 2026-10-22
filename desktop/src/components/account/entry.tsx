import { Button } from "@xsocial/ui";
import { type FormEvent, type ReactNode, useState } from "react";

import { api, attempt } from "@/api";
import { Field } from "@/components/account/field";

// The fewest characters a password may have (MIN_LENGTH in api/src/password.rs); the server
// refuses a shorter one anyway, so this only keeps the button off until it would be taken.
export const MIN_PASSWORD = 12;

// A signed-out device: signing in, or, with an invitation code, creating an account. Accounts
// are invite-only, so creating one starts from the code someone gave the user.
//
//   Email     [jane@acme.com      ]
//   Password  [••••••••••••       ]
//   (Sign in)   Have an invitation code? Create an account
export function Entry() {
	const [creating, setCreating] = useState(false);
	if (creating) return <CreateAccount onBack={() => setCreating(false)} />;
	return <SignIn onCreate={() => setCreating(true)} />;
}

function SignIn({ onCreate }: { onCreate: () => void }) {
	const [email, setEmail] = useState("");
	const [password, setPassword] = useState("");
	const [busy, setBusy] = useState(false);

	async function submit(event: FormEvent) {
		event.preventDefault();
		setBusy(true);
		await attempt(() => api.signIn({ email, password }));
		setBusy(false);
	}

	const ready = email.trim() !== "" && password !== "";
	return (
		<form onSubmit={submit} className="flex flex-col gap-3">
			<Email value={email} onChange={setEmail} />
			<Field
				label="Password"
				type="password"
				autoComplete="current-password"
				required
				value={password}
				onChange={setPassword}
			/>
			<Actions>
				<Button variant="primary" type="submit" disabled={!ready} busy={busy}>
					Sign in
				</Button>
				<Swap onClick={onCreate}>Have an invitation code? Create an account</Swap>
			</Actions>
		</form>
	);
}

// Creating an account with an invitation code. An org's code also makes the user a member of
// that org; an account's code (scripts/invite.sh) only lets them in, to create or join one after.
function CreateAccount({ onBack }: { onBack: () => void }) {
	const [code, setCode] = useState("");
	const [email, setEmail] = useState("");
	const [password, setPassword] = useState("");
	const [busy, setBusy] = useState(false);

	async function submit(event: FormEvent) {
		event.preventDefault();
		setBusy(true);
		await attempt(() => api.createAccount({ code: code.trim(), email, password }));
		setBusy(false);
	}

	const ready = code.trim() !== "" && email.trim() !== "" && password.length >= MIN_PASSWORD;
	return (
		<form onSubmit={submit} className="flex flex-col gap-3">
			<Field
				label="Invitation code"
				autoComplete="off"
				spellCheck={false}
				required
				mono
				value={code}
				onChange={setCode}
				placeholder="The code you were sent"
			/>
			<Email value={email} onChange={setEmail} />
			<NewPassword label="Password" value={password} onChange={setPassword} />
			<Actions>
				<Button variant="primary" type="submit" disabled={!ready} busy={busy}>
					Create account
				</Button>
				<Swap onClick={onBack}>Already have an account? Sign in</Swap>
			</Actions>
		</form>
	);
}

function Email({ value, onChange }: { value: string; onChange: (value: string) => void }) {
	return (
		<Field
			label="Email"
			type="email"
			autoComplete="username"
			spellCheck={false}
			required
			value={value}
			onChange={onChange}
			placeholder="jane@acme.com"
		/>
	);
}

// A password being chosen, with how long it must be under it.
export function NewPassword({
	label,
	value,
	onChange,
}: {
	label: string;
	value: string;
	onChange: (value: string) => void;
}) {
	return (
		<div className="flex flex-col gap-1">
			<Field
				label={label}
				type="password"
				autoComplete="new-password"
				required
				minLength={MIN_PASSWORD}
				value={value}
				onChange={onChange}
			/>
			<p className="text-body-sm text-mute">At least {MIN_PASSWORD} characters.</p>
		</div>
	);
}

function Actions({ children }: { children: ReactNode }) {
	return <div className="flex flex-wrap items-center gap-3">{children}</div>;
}

// The quiet line that swaps signing in for creating an account, and back.
function Swap({ onClick, children }: { onClick: () => void; children: ReactNode }) {
	return (
		<button
			type="button"
			onClick={onClick}
			className="cursor-pointer text-body-sm text-mute hover:text-ink"
		>
			{children}
		</button>
	);
}
