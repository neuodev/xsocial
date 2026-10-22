import { Button } from "@xsocial/ui";
import { type FormEvent, useState } from "react";

import { api, attempt } from "@/api";
import { MIN_PASSWORD, NewPassword } from "@/components/account/entry";
import { Field } from "@/components/account/field";

// Changing the password, folded away until opened: the current one, then the new one. Every
// other device is signed out by it; this one stays signed in, and says it was changed.
export function ChangePassword() {
	const [changed, setChanged] = useState(false);
	return (
		<details className="group">
			<summary className="cursor-pointer text-body-sm text-mute hover:text-ink">
				Change password
			</summary>
			<div className="mt-3">
				<Changing changed={changed} onChanged={() => setChanged(true)} />
			</div>
		</details>
	);
}

function Changing({ changed, onChanged }: { changed: boolean; onChanged: () => void }) {
	if (changed) {
		return (
			<p className="text-body-md text-body">
				Password changed. Your other devices were signed out.
			</p>
		);
	}
	return <PasswordForm onChanged={onChanged} />;
}

function PasswordForm({ onChanged }: { onChanged: () => void }) {
	const [current, setCurrent] = useState("");
	const [password, setPassword] = useState("");
	const [busy, setBusy] = useState(false);

	async function submit(event: FormEvent) {
		event.preventDefault();
		setBusy(true);
		const done = await attempt(() => api.changePassword({ current, password }));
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
			<div>
				<Button variant="primary" type="submit" disabled={!ready} busy={busy}>
					Change password
				</Button>
			</div>
		</form>
	);
}
