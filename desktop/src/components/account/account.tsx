import { Button } from "@xsocial/ui";

import { type AccountStanding, api, toastFailure, type User } from "@/api";
import { Details } from "@/components/account/details";
import { ChangePassword } from "@/components/account/password";
import { Sessions } from "@/components/account/sessions";
import { Group, Row } from "@/components/settings/card";

// The user's account with Xsocial's server, Settings' first page: who they are (their picture and
// name, details.tsx, and their email), changing the password (password.tsx), signing out, and
// the devices they are signed in on (sessions.tsx). Signing in happens before the app opens
// (app.tsx, `Door`), so the user is always signed in here, but the server may be out of reach
// (`unreachable`): then why, with Try again and Sign out. `onRetry` loads the account again, and
// settles once it has, for the changes to their details to hold until then.
//
//   You
//   ┌──────────────────────────────────────────────────────────┐
//   │ Picture                                              (JD) │
//   ├──────────────────────────────────────────────────────────┤
//   │ Name                                             Jane Doe │
//   ├──────────────────────────────────────────────────────────┤
//   │ Email                                      jane@acme.com │
//   ├──────────────────────────────────────────────────────────┤
//   │ Password                               (Change password) │
//   │ Changing it signs your other devices out.                │
//   ├──────────────────────────────────────────────────────────┤
//   │ Sign out                                       (Sign out) │
//   └──────────────────────────────────────────────────────────┘
//   Signed in on
//   ┌ …devices… ┐
export function Account({
	account,
	onRetry,
}: {
	account: AccountStanding;
	onRetry: () => Promise<void>;
}) {
	if (account.state === "signed-out") return null;
	if (account.state === "unreachable") {
		return <OutOfReach reason={account.reason} onRetry={onRetry} />;
	}
	return (
		<>
			<SignedIn user={account.user} reload={onRetry} />
			<Sessions />
		</>
	);
}

// The server could not be reached (offline, or not running in development): why, and a way to
// try again. The app works on meanwhile; signing out still signs this device out.
//
//   You
//   ┌──────────────────────────────────────────────────────────┐
//   │ Out of reach                     (Try again) (Sign out)  │
//   │ The server could not be reached.                          │
//   └──────────────────────────────────────────────────────────┘
function OutOfReach({ reason, onRetry }: { reason: string; onRetry: () => void }) {
	return (
		<Group title="You" help="Your Xsocial account, which your org knows you by.">
			<Row label="Out of reach" help={reason}>
				<Button variant="ghost" onClick={onRetry}>
					Try again
				</Button>
				<SignOut />
			</Row>
		</Group>
	);
}

function SignedIn({ user, reload }: { user: User; reload: () => Promise<void> }) {
	return (
		<Group title="You" help="Your Xsocial account, which your org knows you by.">
			<Details user={user} reload={reload} />
			<Row label="Email">
				<span className="max-w-64 truncate text-body-md text-body">{user.email}</span>
			</Row>
			<Row label="Password" help="Changing it signs your other devices out.">
				<ChangePassword />
			</Row>
			<Row label="Sign out" help="Signs this computer out of Xsocial.">
				<SignOut />
			</Row>
		</Group>
	);
}

function SignOut() {
	return (
		<Button variant="ghost" onClick={() => toastFailure(api.signOut())}>
			Sign out
		</Button>
	);
}
