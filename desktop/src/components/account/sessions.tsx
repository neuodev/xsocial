import type { SessionId } from "@xsocial/common";
import { Button, Skeleton } from "@xsocial/ui";
import { startTransition, useOptimistic } from "react";
import { partition } from "remeda";

import { api, type Session, toastFailure } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Block, Group } from "@/components/settings/card";
import { ago, date } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

/**
 * The devices the user is signed in on, a group of its own, this one first, each with when it
 * signed in and was last used, and a button to sign the others out (this one signs out with
 * Sign out, above).
 *
 *   Signed in on
 *   ┌──────────────────────────────────────────────────────────┐
 *   │ Xsocial on Janes-MacBook-Pro   This device               │
 *   │ Signed in Oct 10, 2026, 8:00 AM · used now               │
 *   │ Xsocial on Office-iMac                       (Sign out)  │
 *   │ Signed in Oct 2, 2026, 9:14 AM · used 3 days ago         │
 *   └──────────────────────────────────────────────────────────┘
 *
 * Signing a device out is optimistic: it leaves the list at once, held until the devices load
 * again, which lists it again if the app refused.
 */
export function Sessions() {
	const [loadedSessions, reload] = useCommand(api.sessions, "", { topics: ["settings"] });
	const [sessions, hide] = useOptimistic(loadedSessions, withoutSession);

	/**
	 * Takes the session `id` off the list at once, ends it, then holds that until the devices have
	 * loaded again.
	 */
	function end(id: SessionId) {
		startTransition(async () => {
			hide(id);
			await toastFailure(api.endSession(id));
			await reload();
		});
	}

	return (
		<Group title="Signed in on" help="Every computer signed in to your account.">
			<Block>
				<SessionList sessions={sessions} onEnd={end} />
			</Block>
		</Group>
	);
}

/**
 * The sessions but the one `ended`; still loading or failed, as they are.
 *
 *   [this Mac, the iMac] without the iMac's → [this Mac]
 */
function withoutSession(sessions: Loaded<Session[]>, ended: SessionId): Loaded<Session[]> {
	if (sessions.state !== "ready") return sessions;
	return { state: "ready", data: sessions.data.filter((session) => session.id !== ended) };
}

/** The devices once they load, this one first; their shape while they do. */
function SessionList({
	sessions,
	onEnd,
}: {
	/** The user's sessions, as shown. */
	sessions: Loaded<Session[]>;
	/** Signs out the session of this id. */
	onEnd: (id: SessionId) => void;
}) {
	if (sessions.state === "loading")
		return <Skeleton className="h-12 w-full" label="Loading your devices" />;
	if (sessions.state === "failed") return <Unavailable what="your devices" />;
	return (
		<ul className="flex flex-col gap-3">
			{thisFirst(sessions.data).map((session) => (
				<SessionItem key={session.id} session={session} onEnd={onEnd} />
			))}
		</ul>
	);
}

/**
 * This device's session first, then the others as the server ordered them.
 *
 *   [iMac, this Mac, laptop] → [this Mac, iMac, laptop]
 */
function thisFirst(sessions: Session[]): Session[] {
	const [current, others] = partition(sessions, (session) => session.current);
	return [...current, ...others];
}

/**
 * One device: its name, when it signed in and was last used, and signing it out.
 *
 *   Xsocial on Office-iMac                       (Sign out)
 *   Signed in Oct 2, 2026, 9:14 AM · used 3 days ago
 */
function SessionItem({ session, onEnd }: { session: Session; onEnd: (id: SessionId) => void }) {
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
			<End session={session} onEnd={onEnd} />
		</li>
	);
}

/** "This device", beside this device's name; nothing beside the others'. */
function ThisDevice({ current }: { current: boolean }) {
	if (!current) return null;
	return (
		<span className="shrink-0 rounded-full bg-hairline-soft px-2 text-eyebrow text-body">
			This device
		</span>
	);
}

/** Signs another device out; none for this one. */
function End({ session, onEnd }: { session: Session; onEnd: (id: SessionId) => void }) {
	if (session.current) return null;
	return (
		<Button variant="ghost" onClick={() => onEnd(session.id)}>
			Sign out
		</Button>
	);
}
