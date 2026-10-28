import type { Wire } from "@/live/room";

// Rooms taking turns on one socket, which has one item open at a time (the org's object holds
// one per socket; `update` and `close` name none): the room made last is on it, those under it
// quiet until it goes. A ref's peek opened over an issue's page has the socket; the issue's room
// says nothing meanwhile (its edits wait in its copy), and as the peek closes it opens again,
// sending its whole copy, which holds them (room.ts, `caughtUp`):
//
//   issue opened   rooms [issue]        socket: issue
//   ref opened     rooms [issue, ref]   socket: ref    (the object leaves issue for it)
//   ref closed     rooms [issue]        socket: issue  (opened again, its copy sent whole)
//
// `takingTurns(wire)` gives the way to make each room's own wire: `const { wire, done } =
// turn()`, its `done` called once the room closed.
export function takingTurns(base: Wire): () => { wire: Wire; done: () => void } {
	// The rooms, the one made last at the end: it alone has the socket.
	const turns: Turn[] = [];

	// Takes `turn` off; when it had the socket, the room under it opens again.
	const leave = (turn: Turn) => {
		const had = turns.at(-1) === turn;
		const at = turns.indexOf(turn);
		if (at >= 0) turns.splice(at, 1);
		const next = turns.at(-1);
		if (!had || next === undefined) return;
		for (const resume of next.resumes) resume();
	};

	return () => {
		const turn: Turn = { resumes: new Set() };
		turns.push(turn);
		// What it says goes out only while it has the socket; what it hears is the socket's (a
		// room ignores what is of another item); it opens again as the socket comes back, and as
		// its turn does (`resumes`).
		const wire: Wire = {
			say: (said) => {
				if (turns.at(-1) === turn) base.say(said);
			},
			hear: base.hear,
			reset: (listener) => {
				turn.resumes.add(listener);
				const stop = base.reset(listener);
				return () => {
					turn.resumes.delete(listener);
					stop();
				};
			},
		};
		return { wire, done: () => leave(turn) };
	};
}

// A room's turn on the socket: what opens it again once it is its turn back.
type Turn = { resumes: Set<() => void> };
