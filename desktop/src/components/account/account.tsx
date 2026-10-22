import { Button, Skeleton } from "@xsocial/ui";

import { api, attempt, type Signed } from "@/api";
import { Entry } from "@/components/account/entry";
import { ChangePassword } from "@/components/account/password";
import { Sessions } from "@/components/account/sessions";
import { Card } from "@/components/settings/card";
import type { Loaded } from "@/hooks/command";

// The user's account with Xsocial's server, first in Settings: signing in (or creating an
// account with an invitation code) while signed out; once signed in, who they are, signing out,
// the devices they are signed in on, and changing the password. For now the app's own data stays
// on this computer either way: signing in only proves who the user is to their org.
//
// `account` is loaded once for the window (app.tsx, quietly: the server may be out of reach for
// a while, and it reloads with every change), and `onRetry` loads it again.
export function Account({
	account,
	onRetry,
}: {
	account: Loaded<Signed | null>;
	onRetry: () => void;
}) {
	return (
		<Card
			title="Account"
			help="Your Xsocial account, which your org knows you by. Your leads and activity stay on this computer for now."
			keywords={["sign in", "sign out", "log in", "password", "invitation", "devices"]}
		>
			<AccountBody account={account} onRetry={onRetry} />
		</Card>
	);
}

function AccountBody({
	account,
	onRetry,
}: {
	account: Loaded<Signed | null>;
	onRetry: () => void;
}) {
	if (account.state === "loading") {
		return <Skeleton className="h-24 w-full" label="Loading your account" />;
	}
	if (account.state === "failed") return <OutOfReach error={account.error} onRetry={onRetry} />;
	if (account.data === null) return <Entry />;
	return (
		<>
			<SignedIn email={account.data.user.email} />
			<ChangePassword />
			<Sessions />
		</>
	);
}

// The server could not be reached (offline, or not running in development): why, and a way to
// try again. Nothing else in the app waits on it.
function OutOfReach({ error, onRetry }: { error: string; onRetry: () => void }) {
	return (
		<div className="flex items-center gap-3">
			<p className="flex-1 text-body-md text-body">{error}</p>
			<Button variant="ghost" onClick={onRetry}>
				Try again
			</Button>
		</div>
	);
}

//   Signed in as jane@acme.com                                   (Sign out)
function SignedIn({ email }: { email: string }) {
	return (
		<div className="flex items-center gap-3">
			<p className="min-w-0 flex-1 truncate text-body-md text-body">
				Signed in as <span className="text-ink">{email}</span>
			</p>
			<Button variant="ghost" onClick={() => attempt(api.signOut)}>
				Sign out
			</Button>
		</div>
	);
}
