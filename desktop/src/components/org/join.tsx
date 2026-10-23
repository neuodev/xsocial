import { Button } from "@xsocial/ui";
import { type FormEvent, useState } from "react";

import { api, attempt } from "@/api";
import { Field } from "@/components/account/field";

// The longest org name the server takes (api/src/orgs.rs).
const MAX_NAME = 100;

// Joining an org with the invitation code an admin of it sent, or creating one, which the user
// becomes the admin of. Either way this device works in it from then on.
//
//   Invitation code  [                    ] (Join)
//   Org name         [Acme                ] (Create)
export function JoinOrCreate() {
	return (
		<div className="flex flex-col gap-3">
			<Join />
			<Create />
		</div>
	);
}

function Join() {
	const [code, setCode] = useState("");
	const [busy, setBusy] = useState(false);

	async function submit(event: FormEvent) {
		event.preventDefault();
		setBusy(true);
		const joined = await attempt(() => api.joinOrg(code.trim()));
		setBusy(false);
		if (joined) setCode("");
	}

	return (
		<form onSubmit={submit} className="flex items-end gap-3">
			<div className="flex-1">
				<Field
					label="Invitation code"
					autoComplete="off"
					spellCheck={false}
					mono
					value={code}
					onChange={setCode}
					placeholder="The code an admin sent you"
				/>
			</div>
			<Button variant="ghost" type="submit" disabled={code.trim() === ""} busy={busy}>
				Join
			</Button>
		</form>
	);
}

// Creating an org, which the user becomes the admin of.
//
//   Org name  [Acme                ] (Create)
export function Create({ label = "Or create an org" }: { label?: string }) {
	const [name, setName] = useState("");
	const [busy, setBusy] = useState(false);

	async function submit(event: FormEvent) {
		event.preventDefault();
		setBusy(true);
		const created = await attempt(() => api.createOrg(name));
		setBusy(false);
		if (created) setName("");
	}

	return (
		<form onSubmit={submit} className="flex items-end gap-3">
			<div className="flex-1">
				<Field
					label={label}
					dir="auto"
					maxLength={MAX_NAME}
					value={name}
					onChange={setName}
					placeholder="Its name, e.g. Acme"
				/>
			</div>
			<Button variant="ghost" type="submit" disabled={name.trim() === ""} busy={busy}>
				Create
			</Button>
		</form>
	);
}
