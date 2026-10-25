import { Button, Skeleton } from "@xsocial/ui";

import { api, attempt, type Session } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Block, Group } from "@/components/settings/card";
import { ago, date } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

// The devices the user is signed in on, a group of its own, this one first, each with when it
// signed in and was last used, and a button to sign the others out (this one signs out with
// Sign out, above).
//
//   Signed in on
//   ┌──────────────────────────────────────────────────────────┐
//   │ Xsocial on Janes-MacBook-Pro   This device               │
//   │ Signed in Oct 10, 2026, 8:00 AM · used now               │
//   │ Xsocial on Office-iMac                       (Sign out)  │
//   │ Signed in Oct 2, 2026, 9:14 AM · used 3 days ago         │
//   └──────────────────────────────────────────────────────────┘
export function Sessions() {
	const [sessions] = useCommand(api.sessions);
	return (
		<Group title="Signed in on" help="Every computer signed in to your account.">
			<Block>
				<SessionList sessions={sessions} />
			</Block>
		</Group>
	);
}

function SessionList({ sessions }: { sessions: Loaded<Session[]> }) {
	if (sessions.state === "loading") {
		return <Skeleton className="h-12 w-full" label="Loading your devices" />;
	}
	if (sessions.state === "failed") return <Unavailable what="your devices" />;
	return (
		<ul className="flex flex-col gap-3">
			{thisFirst(sessions.data).map((session) => (
				<SessionItem key={session.id} session={session} />
			))}
		</ul>
	);
}

// This device's session first, then the others as the server ordered them.
function thisFirst(sessions: Session[]): Session[] {
	return [
		...sessions.filter((session) => session.current),
		...sessions.filter((session) => !session.current),
	];
}

function SessionItem({ session }: { session: Session }) {
	return (
		<li className="flex items-center gap-3">
			<div className="min-w-0 flex-1">
				<p className="flex items-center gap-2 text-body-md text-ink">
					<span className="truncate">{session.device}</span>
					<ThisDevice current={session.current} />
				</p>
				<p className="text-body-sm text-mute">
					Signed in {date(session.createdAt)} · used {ago(session.usedAt, Date.now())}
				</p>
			</div>
			<End session={session} />
		</li>
	);
}

function ThisDevice({ current }: { current: boolean }) {
	if (!current) return null;
	return (
		<span className="shrink-0 rounded-full bg-hairline-soft px-2 text-eyebrow text-body">
			This device
		</span>
	);
}

// Signs another device out; none for this one.
function End({ session }: { session: Session }) {
	if (session.current) return null;
	return (
		<Button variant="ghost" onClick={() => attempt(() => api.endSession(session.id))}>
			Sign out
		</Button>
	);
}
