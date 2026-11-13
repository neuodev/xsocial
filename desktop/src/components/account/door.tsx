import { Button, Skeleton } from "@xsocial/ui";

import { api, toastFailure } from "@/api";
import { Entry } from "@/components/account/entry";
import { Welcome } from "@/components/account/welcome";
import { Create } from "@/components/org/join";

// What the window shows instead of the app until the user may use it (app.tsx, `Door`): no one
// uses Xsocial without signing in, existing users with their data on this computer included, and
// then working in an org. The native side holds to it too: MCP refuses its tools, and the
// scheduled runs, the writer and the publisher wait, while no one is signed in.

// Signing in, or creating an account with an invitation code.
export function SignInFirst() {
	return (
		<Welcome
			title="Sign in to Xsocial"
			help="Accounts are by invitation: create yours with the 5-digit code you were sent."
		>
			<Entry />
		</Welcome>
	);
}

// Signed in, in no org yet: naming their own. Someone an org invited joined it with their
// account, so this is for those who came in with an account's code (scripts/invite.sh), or who
// left every org; joining another org with an admin's code is in Settings, once in one.
export function OrgFirst({ email }: { email: string }) {
	return (
		<Welcome
			title="Name your org"
			help="Xsocial works in an org: your team, its leads and its LinkedIn accounts. You'll be its admin."
		>
			<Create label="Org name" />
			<SignedInAs email={email} />
		</Welcome>
	);
}

//   Signed in as jane@acme.com · Sign out
function SignedInAs({ email }: { email: string }) {
	return (
		<p className="border-hairline-soft border-t pt-4 text-body-sm text-mute">
			Signed in as <span className="text-body">{email}</span> ·{" "}
			<button
				type="button"
				onClick={() => toastFailure(api.signOut())}
				className="cursor-pointer hover:text-ink"
			>
				Sign out
			</button>
		</p>
	);
}

// While the account loads: the card's shape.
export function Opening() {
	return (
		<Welcome title="Xsocial" help="Opening your account.">
			<Skeleton className="h-40 w-full" label="Loading your account" />
		</Welcome>
	);
}

// The account could not be read at all (the system's credential store failed): why, and a way
// to try again.
export function CouldNotOpen({ error, onRetry }: { error: string; onRetry: () => void }) {
	return (
		<Welcome title="Xsocial" help="Could not read your account on this computer.">
			<p className="text-body-md text-body">{error}</p>
			<div>
				<Button variant="primary" onClick={onRetry}>
					Try again
				</Button>
			</div>
		</Welcome>
	);
}
