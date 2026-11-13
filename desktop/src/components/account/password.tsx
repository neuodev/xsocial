import { Button, Dialog } from "@xsocial/ui";
import { type FormEvent, useState } from "react";

import { api, toastFailure } from "@/api";
import { MIN_PASSWORD, NewPassword } from "@/components/account/entry";
import { Field } from "@/components/account/field";
import { toastDone } from "@/toasts";

// Changing the password: a button on the Password row (account.tsx) that opens a small dialog
// with the current password, then the new one. Every other device is signed out by it; this one stays signed in,
// and a toast says so as the dialog closes.
//
//   (Change password)
//   ┌ Change password ─────────────────── [×] ┐
//   │ Your other devices are signed out.       │
//   │ Current password  [••••••••••••      👁] │
//   │ New password      [                  👁] │
//   │ At least 12 characters.                  │
//   │                       (Change password) │
//   └──────────────────────────────────────────┘
export function ChangePassword() {
	const [open, setOpen] = useState(false);

	function changed() {
		setOpen(false);
		toastDone("Password changed. Your other devices were signed out.");
	}

	return (
		<>
			<Button variant="ghost" onClick={() => setOpen(true)}>
				Change password
			</Button>
			<Dialog
				open={open}
				onOpenChange={setOpen}
				size="small"
				title="Change password"
				description="Your other devices are signed out; this one stays signed in."
			>
				<PasswordForm onChanged={changed} />
			</Dialog>
		</>
	);
}

function PasswordForm({ onChanged }: { onChanged: () => void }) {
	const [current, setCurrent] = useState("");
	const [password, setPassword] = useState("");
	const [busy, setBusy] = useState(false);

	async function submit(event: FormEvent) {
		event.preventDefault();
		setBusy(true);
		const done = await toastFailure(api.changePassword({ current, password }));
		setBusy(false);
		if (done) onChanged();
	}

	const ready = current !== "" && password.length >= MIN_PASSWORD;
	return (
		<form onSubmit={submit} className="flex flex-col gap-3">
			<Field
				label="Current password"
				type="password"
				autoComplete="current-password"
				required
				value={current}
				onChange={setCurrent}
			/>
			<NewPassword label="New password" value={password} onChange={setPassword} />
			<div className="flex justify-end">
				<Button variant="primary" type="submit" disabled={!ready} busy={busy}>
					Change password
				</Button>
			</div>
		</form>
	);
}
