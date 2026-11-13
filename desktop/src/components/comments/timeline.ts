import type { Issue } from "@/api";

// What a thing's activity shows (an issue's, an idea's), oldest first: what happened to it, read
// from its own times (the API keeps no history of its changes, so only who made it is known),
// between its threads of comments.
//
//   (j) jane created the issue · 15 days ago         created, by `createdBy`, at `createdAt`
//   (◔) Started · 13 days ago                        started, at `startedAt` (an issue's)
//   ┌ (j) jane · 6 days ago ──────────────────┐
//   │ Published.                              │      a thread
//   └─────────────────────────────────────────┘
//   (●) Completed · 6 days ago                       completed or canceled, at `completedAt`

// Something that happened to it: what, when, and who did it when that is known.
export type ThingEvent = {
	what: "created" | "started" | "completed" | "canceled";
	at: number;
	by: string | null;
};

// A comment, as a thread shows it, an issue's and an idea's alike (`IssueComment`, `IdeaComment`
// in api.ts, each with what it is on besides).
export type Said = {
	id: string;
	parentId: string | null;
	body: string;
	createdBy: string;
	createdAt: number;
	updatedAt: number;
};

// A thread: the comment opening it, and the replies to it, oldest first.
export type Opening = Said & { replies: readonly Said[] };

// One line of the activity: an event, or a thread.
export type Entry =
	| { kind: "event"; key: string; event: ThingEvent }
	| { kind: "comment"; key: string; comment: Opening };

// An issue's events, in the order they happened: made; started, once it was ever in progress or
// in review; then done or canceled, while it is.
export function eventsOf(issue: Issue): ThingEvent[] {
	const events: ThingEvent[] = [{ what: "created", at: issue.createdAt, by: issue.createdBy }];
	if (issue.startedAt !== null) events.push({ what: "started", at: issue.startedAt, by: null });
	const closed = closedEvent(issue);
	if (closed !== null) events.push(closed);
	return events;
}

// Its last event, when it is closed: completed while done, canceled while canceled.
function closedEvent(issue: Issue): ThingEvent | null {
	if (issue.completedAt === null) return null;
	if (issue.status === "done") return { what: "completed", at: issue.completedAt, by: null };
	if (issue.status === "canceled") return { what: "canceled", at: issue.completedAt, by: null };
	return null;
}

// The events and the threads loaded so far, by time, an event before a thread of the same
// moment. While more threads are still to load (`more`), the events after the last one loaded
// wait for them, so a later page never lands above an event that came after it:
//
//   events made 1, started 5, completed 9; threads at 3 and 6, more to load
//   → made 1, thread 3, started 5, thread 6 (completed 9 waits)
export function timeline({
	events,
	comments,
	more,
}: {
	events: ThingEvent[];
	comments: readonly Opening[];
	more: boolean;
}): Entry[] {
	const last = comments.at(-1);
	const shown = events.filter((event) => !more || last === undefined || event.at <= last.createdAt);
	const entries: Entry[] = [
		...shown.map((event): Entry => ({ kind: "event", key: event.what, event })),
		...comments.map((comment): Entry => ({ kind: "comment", key: comment.id, comment })),
	];
	return entries.sort((one, other) => timeOf(one) - timeOf(other) || rank(one) - rank(other));
}

// What was just said or taken back in a thread while the server answers, shown at once over the
// threads loaded until they load again: a comment written (a thread opened, or a reply in one,
// by its `parentId`), or one deleted.
export type Spoken = { kind: "said"; said: Said } | { kind: "gone"; id: string };

// The threads loaded, as `spoken` changes them, in order: each comment written ends its thread's
// replies, or, opening one, the threads; each deleted leaves, a thread with its replies.
//
//   [t1 [r1]] + said r2 in t1 → [t1 [r1, r2]]
//   [t1 [r1]] + said t2       → [t1 [r1], t2 []]
//   [t1 [r1], t2] + gone r1   → [t1 [], t2]; + gone t1 → [t2]
export function spokenOver(threads: readonly Opening[], spoken: readonly Spoken[]): Opening[] {
	return spoken.reduce<Opening[]>((shown, each) => applySpoken(shown, each), [...threads]);
}

function applySpoken(threads: Opening[], spoken: Spoken): Opening[] {
	if (spoken.kind === "gone") {
		return threads
			.filter((thread) => thread.id !== spoken.id)
			.map((thread) => ({
				...thread,
				replies: thread.replies.filter((reply) => reply.id !== spoken.id),
			}));
	}
	const { said } = spoken;
	if (said.parentId === null) return [...threads, { ...said, replies: [] }];
	return threads.map((thread) => {
		if (thread.id !== said.parentId) return thread;
		return { ...thread, replies: [...thread.replies, said] };
	});
}

// A comment just written, as it shows until the server has it: by `by`, at `at`, its id made up
// ("pending:<at>") until its own comes back with the reload.
export function pendingSaid({
	body,
	replyTo,
	by,
	at,
}: {
	body: string;
	replyTo: string | null;
	by: string;
	at: number;
}): Said {
	return {
		id: `pending:${at}`,
		parentId: replyTo,
		body,
		createdBy: by,
		createdAt: at,
		updatedAt: at,
	};
}

function timeOf(entry: Entry): number {
	if (entry.kind === "event") return entry.event.at;
	return entry.comment.createdAt;
}

// Of two entries at the same moment, the event first.
function rank(entry: Entry): number {
	if (entry.kind === "event") return 0;
	return 1;
}
