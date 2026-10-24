// The list's groups, as Linear groups a list under a sticky header: by when each ref was saved,
// the latest first, in local days.
//
// | saved                         | group        |
// | ----------------------------- | ------------ |
// | since midnight                | Today        |
// | the day before                | Yesterday    |
// | 2 to 6 days before today      | Last 7 days  |
// | 7 to 29 days before today     | Last 30 days |
// | before then                   | Older        |
const BOUNDS = [
	{ label: "Today", daysBefore: 0 },
	{ label: "Yesterday", daysBefore: 1 },
	{ label: "Last 7 days", daysBefore: 6 },
	{ label: "Last 30 days", daysBefore: 29 },
] as const;

const OLDER = "Older";

// A group: its header's label, and its refs, in the list's order.
export type Group<T> = { label: string; refs: T[] };

// `refs` (the latest saved first, as the list holds them) in their groups, each once, in order;
// a group with none is left out. On Oct 24 at 13:00, refs saved Oct 24 09:00, Oct 24 08:00 and
// Oct 20 → Today (2), Last 7 days (1).
export function groupsOf<T extends { createdAt: number }>(refs: T[], now: Date): Group<T>[] {
	const groups: Group<T>[] = [];
	for (const saved of refs) {
		const label = groupOf(saved.createdAt, now);
		const last = groups.at(-1);
		// The list is in order, so a ref goes with the one before it or starts the next group.
		if (last !== undefined && last.label === label) last.refs.push(saved);
		else groups.push({ label, refs: [saved] });
	}
	return groups;
}

// The group of a ref saved at `createdAt`: the first whose start it is at or after. A group starts
// at local midnight `daysBefore` days before today's: on Oct 24, Yesterday starts Oct 23 00:00.
export function groupOf(createdAt: number, now: Date): string {
	const found = BOUNDS.find((bound) => createdAt >= midnight(now, bound.daysBefore));
	if (found === undefined) return OLDER;
	return found.label;
}

// Local midnight `daysBefore` days before `now`'s day, in milliseconds; a calendar day, so a
// day an hour short or long (summer time) still starts at midnight.
function midnight(now: Date, daysBefore: number): number {
	return new Date(now.getFullYear(), now.getMonth(), now.getDate() - daysBefore).getTime();
}
