import { safeAsync } from "@xsocial/common";
import { Button } from "@xsocial/ui";
import { type FormEvent, type ReactNode, useState } from "react";

import { api, attempt, type Invited } from "@/api";
import { Field } from "@/components/account/field";
import { ROLE_LABELS } from "@/components/org/members";
import { toast } from "@/toasts";

// The fewest characters a password may have (MIN_LENGTH in api/src/password.rs); the server
// refuses a shorter one anyway, so this only keeps the button off until it would be taken.
export const MIN_PASSWORD = 12;

// A signed-out device: signing in, or, with an invitation code, creating an account. Accounts
// are invite-only, so creating one starts from the code someone gave the user, which already
// says whose account it is.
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

// Accepting an invitation, code first: an invitation is made out to one email, so once the code
// is read the user only adds a password. With an org's code they join that org; with an
// account's code (scripts/invite.sh) they name their own org next. An email that already has an
// account signs in with its password instead, and joins.
function CreateAccount({ onBack }: { onBack: () => void }) {
	const [read, setRead] = useState<Read | null>(null);
	if (read === null) return <CodeStep onRead={setRead} onBack={onBack} />;
	return <PasswordStep read={read} onOther={() => setRead(null)} />;
}

// A code, and what it was read as.
type Read = { code: string; invited: Invited };

// The 5 digits an invitation's code is: "04821".
const CODE = /^\d{5}$/;

//   Invitation code  [04821]
//   (Continue)   Already have an account? Sign in
function CodeStep({ onRead, onBack }: { onRead: (read: Read) => void; onBack: () => void }) {
	const [code, setCode] = useState("");
	const [busy, setBusy] = useState(false);

	// A code that opens nothing raises a toast saying why, and keeps the field.
	async function submit(event: FormEvent) {
		event.preventDefault();
		setBusy(true);
		const typed = code.trim();
		const result = await safeAsync(() => api.lookUpInvitation(typed));
		setBusy(false);
		const error = result.error();
		if (error) return toast(error.message);
		onRead({ code: typed, invited: result.unwrap() });
	}

	return (
		<form onSubmit={submit} className="flex flex-col gap-3">
			<Field
				label="Invitation code"
				autoComplete="one-time-code"
				inputMode="numeric"
				spellCheck={false}
				required
				mono
				maxLength={5}
				value={code}
				onChange={setCode}
				placeholder="5 digits"
			/>
			<Actions>
				<Button variant="primary" type="submit" disabled={!CODE.test(code.trim())} busy={busy}>
					Continue
				</Button>
				<Swap onClick={onBack}>Already have an account? Sign in</Swap>
			</Actions>
		</form>
	);
}

//   You're invited to join Acme as a member.
//   Email     [omar@acme.com      ]   (fixed: the invitation's)
//   Password  [••••••••••••       ]
//   (Create account)   Use another code
function PasswordStep({ read, onOther }: { read: Read; onOther: () => void }) {
	const { code, invited } = read;
	const [password, setPassword] = useState("");
	const [busy, setBusy] = useState(false);

	async function submit(event: FormEvent) {
		event.preventDefault();
		setBusy(true);
		await attempt(() => api.acceptInvitation({ code, password }));
		setBusy(false);
	}

	const ready = invited.hasAccount ? password !== "" : password.length >= MIN_PASSWORD;
	return (
		<form onSubmit={submit} className="flex flex-col gap-3">
			<Invitation invited={invited} />
			<Field
				label="Email"
				type="email"
				autoComplete="username"
				disabled
				value={invited.email}
				onChange={() => undefined}
			/>
			<Password invited={invited} value={password} onChange={setPassword} />
			<Actions>
				<Button variant="primary" type="submit" disabled={!ready} busy={busy}>
					<Accept invited={invited} />
				</Button>
				<Swap onClick={onOther}>Use another code</Swap>
			</Actions>
		</form>
	);
}

// What the code brings the user into, in a sentence.
function Invitation({ invited }: { invited: Invited }) {
	return <p className="text-body-md text-body">{invitation(invited)}</p>;
}

function invitation({ org, role, hasAccount }: Invited): string {
	if (org === null && hasAccount) return "You already have an account: sign in to it.";
	if (org === null) return "Create your Xsocial account. You'll name your org next.";
	const as = role === null ? "" : ` as ${ROLE_LABELS[role].toLowerCase()}`;
	if (hasAccount) return `Sign in to your account to join ${org.name}${as}.`;
	return `You're invited to join ${org.name}${as}.`;
}

// The account's password if it has one, else a new one being chosen.
function Password({
	invited,
	value,
	onChange,
}: {
	invited: Invited;
	value: string;
	onChange: (value: string) => void;
}) {
	if (!invited.hasAccount)
		return <NewPassword label="Password" value={value} onChange={onChange} />;
	return (
		<Field
			label="Password"
			type="password"
			autoComplete="current-password"
			required
			value={value}
			onChange={onChange}
		/>
	);
}

function Accept({ invited }: { invited: Invited }) {
	if (!invited.hasAccount) return "Create account";
	if (invited.org === null) return "Sign in";
	return "Sign in and join";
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
