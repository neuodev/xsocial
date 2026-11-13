import { Button } from "@xsocial/ui";
import { type FormEvent, useState } from "react";

import { api, toastFailure } from "@/api";
import { Field } from "@/components/account/field";

// The longest org name the server takes (api/src/orgs.rs).
const MAX_NAME = 100;

// How many digits an invitation code has (api/src/secrets.rs, `code`).
const CODE_DIGITS = 5;

// Both buttons are as wide, so the two fields line up whatever their words.
const BUTTON = "w-24 justify-center";

// Joining an org with the invitation code an admin of it sent, or creating one, which the user
// becomes the admin of; in the dialog the org switcher opens (switcher.tsx). Either way this
// device works in it from then on, and `onDone` closes the dialog.
//
//   Invitation code
//   [04821                     ]  (  Join  )
//   ─────────────── or ───────────────
//   Name of your new org
//   [Acme                      ]  ( Create )
export function JoinOrCreate({ onDone }: { onDone: () => void }) {
	return (
		<div className="flex flex-col gap-4">
			<Join onDone={onDone} />
			<Or />
			<Create label="Name of your new org" onDone={onDone} />
		</div>
	);
}

function Join({ onDone }: { onDone: () => void }) {
	const [code, setCode] = useState("");
	const [busy, setBusy] = useState(false);

	async function submit(event: FormEvent) {
		event.preventDefault();
		setBusy(true);
		const joined = await toastFailure(api.joinOrg(code.trim()));
		setBusy(false);
		if (!joined) return;
		setCode("");
		onDone();
	}

	return (
		<form onSubmit={submit} className="flex items-end gap-3">
			<div className="flex-1">
				<Field
					label="Invitation code"
					autoComplete="off"
					spellCheck={false}
					inputMode="numeric"
					maxLength={CODE_DIGITS}
					mono
					value={code}
					onChange={setCode}
					placeholder="04821"
				/>
			</div>
			<Button
				variant="ghost"
				type="submit"
				disabled={code.trim() === ""}
				busy={busy}
				className={BUTTON}
			>
				Join
			</Button>
		</form>
	);
}

// A hairline on either side of "or", between joining and creating.
function Or() {
	return (
		<div className="flex items-center gap-3 text-body-sm text-mute">
			<span className="h-px flex-1 bg-hairline" />
			or
			<span className="h-px flex-1 bg-hairline" />
		</div>
	);
}

// Creating an org, which the user becomes the admin of; `onDone` once it is made. Also the only
// way in for someone in no org yet (account/door.tsx).
//
//   Org name  [Acme                ] (Create)
export function Create({ label, onDone }: { label: string; onDone?: () => void }) {
	const [name, setName] = useState("");
	const [busy, setBusy] = useState(false);

	async function submit(event: FormEvent) {
		event.preventDefault();
		setBusy(true);
		const created = await toastFailure(api.createOrg(name));
		setBusy(false);
		if (!created) return;
		setName("");
		onDone?.();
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
					placeholder="Acme"
				/>
			</div>
			<Button
				variant="ghost"
				type="submit"
				disabled={name.trim() === ""}
				busy={busy}
				className={BUTTON}
			>
				Create
			</Button>
		</form>
	);
}
