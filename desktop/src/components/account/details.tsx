import { Avatar, Editable, Tooltip } from "@xsocial/ui";
import { Pencil } from "lucide-react";
import { startTransition, useOptimistic, useTransition } from "react";

import { api, pictureOf, toastFailure, type User } from "@/api";
import { Row } from "@/components/settings/card";

// What the org sees the user by, in the Account group's first rows: their picture, on their disc
// wherever they show (an issue's assignee, a comment's writer, the members), and their name.
//
//   ┌──────────────────────────────────────────────────────────┐
//   │ Picture                                              (JD) │
//   │ Shown on your disc wherever your org sees you.            │
//   ├──────────────────────────────────────────────────────────┤
//   │ Name                                             Jane Doe │
//   │ What your org sees you by.                                │
//   └──────────────────────────────────────────────────────────┘
//
// Both are optimistic: the change shows at once and holds until the account loads again
// (`reload`); a failure toasts, and the reload puts back what was saved.
export function Details({ user, reload }: { user: User; reload: () => Promise<void> }) {
	return (
		<>
			<Picture user={user} reload={reload} />
			<Name user={user} reload={reload} />
		</>
	);
}

// The user's picture: their disc, a row's own size, darkens with a pencil on hover, and opens the
// system's picker when clicked (the app crops what is chosen square and shrinks it, natively),
// the pencil staying until the new one is up. Their initials show until they pick one.
//
//   Picture                                               (JD)
//   Shown on your disc wherever your org sees you.
function Picture({ user, reload }: { user: User; reload: () => Promise<void> }) {
	const [pictureAt, show] = useOptimistic(user.pictureAt);
	const [picking, startPicking] = useTransition();

	// The picker is the system's, so the new picture shows once it is up: its `pictureAt`, held
	// until the account loads again. Cancelled, nothing changes.
	function change() {
		/** Opens the system's picker and shows the picture picked, if any. */
		async function pick() {
			const picked = await api.pickPicture();
			if (picked === null) return;
			startTransition(() => show(picked.pictureAt));
		}

		startPicking(async () => {
			await toastFailure(pick());
			await reload();
		});
	}

	return (
		<Row label="Picture" help="Shown on your disc wherever your org sees you.">
			<Tooltip label="Change your picture">
				<button
					type="button"
					aria-label="Change your picture"
					aria-busy={picking}
					onClick={change}
					className="group relative rounded-full focus-visible:outline-2 focus-visible:outline-link"
				>
					<Avatar
						label={user.name}
						url={pictureOf({ id: user.id, pictureAt })}
						size="md"
						tint={user.id}
					/>
					<EditOverlay />
				</button>
			</Tooltip>
		</Row>
	);
}

// The disc's hover: darkened by the scrim, a pencil in its middle, saying a click edits it. It
// shows on hover and keyboard focus, and stays while the new picture is being made (the button's
// `aria-busy`).
//
//   (JD)  →  (✎)  on hover
function EditOverlay() {
	return (
		<span
			aria-hidden="true"
			className="absolute inset-0 flex items-center justify-center rounded-full bg-scrim text-white opacity-0 transition-opacity group-hover:opacity-100 group-focus-visible:opacity-100 group-aria-busy:opacity-100"
		>
			<Pencil className="size-4" />
		</span>
	);
}

// The user's name, edited where it shows: it saves on Enter or when left, if it changed; Escape,
// or leaving it blank, puts back what was saved (`Editable`). What was typed shows until the
// account loads again with it.
function Name({ user, reload }: { user: User; reload: () => Promise<void> }) {
	async function save(name: string): Promise<boolean> {
		const saved = await toastFailure(api.updateAccount({ name }));
		await reload();
		return saved;
	}

	return (
		<Row label="Name" help="What your org sees you by.">
			<div className="w-64">
				<Editable
					value={user.name}
					save={save}
					label="Your name"
					singleLine
					className="text-end text-body-md text-body"
				/>
			</div>
		</Row>
	);
}
