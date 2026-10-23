import { Button } from "@xsocial/ui";

import { type AccountStanding, api, attempt } from "@/api";
import { ChangePassword } from "@/components/account/password";
import { Sessions } from "@/components/account/sessions";
import { Card } from "@/components/settings/card";

// The user's account with Xsocial's server, Settings' first tab: who they are, changing the
// password (password.tsx), signing out, and the devices they are signed in on. Signing in
// happens before the app opens (app.tsx, `Door`), so the user is always signed in here, but the
// server may be out of reach (`unreachable`): then why, with Try again and Sign out.
export function Account({ account, onRetry }: { account: AccountStanding; onRetry: () => void }) {
	return (
		<Card title="Account" help="Your Xsocial account, which your org knows you by.">
			<AccountBody account={account} onRetry={onRetry} />
		</Card>
	);
}

function AccountBody({ account, onRetry }: { account: AccountStanding; onRetry: () => void }) {
	if (account.state === "signed-out") return null;
	if (account.state === "unreachable") {
		return <OutOfReach reason={account.reason} onRetry={onRetry} />;
	}
	return (
		<>
			<SignedIn email={account.user.email} />
			<Sessions />
		</>
	);
}

// The server could not be reached (offline, or not running in development): why, and a way to
// try again. The app works on meanwhile; signing out still signs this device out.
function OutOfReach({ reason, onRetry }: { reason: string; onRetry: () => void }) {
	return (
		<div className="flex items-center gap-3">
			<p className="flex-1 text-body-md text-body">{reason}</p>
			<Button variant="ghost" onClick={onRetry}>
				Try again
			</Button>
			<SignOut />
		</div>
	);
}

//   Signed in as jane@acme.com                 (Change password) (Sign out)
function SignedIn({ email }: { email: string }) {
	return (
		<div className="flex items-center gap-3">
			<p className="min-w-0 flex-1 truncate text-body-md text-body">
				Signed in as <span className="text-ink">{email}</span>
			</p>
			<ChangePassword />
			<SignOut />
		</div>
	);
}

function SignOut() {
	return (
		<Button variant="ghost" onClick={() => attempt(api.signOut)}>
			Sign out
		</Button>
	);
}
