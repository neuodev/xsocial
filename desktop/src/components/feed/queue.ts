// Which item of an inbox's list is open (inbox.tsx), Linear's Inbox: the one asked for while it
// is in the list; once it leaves (settled, snoozed, ranked elsewhere), the one that came after
// it, in its place, so working the list down never jumps back to the top; the last when the
// list ends before that place; none for an empty list. Pure, so it is tested without a window.
//
// | ids        | wanted | at (where it was) | open |
// | ---------- | ------ | ----------------- | ---- |
// | a b c      | b      | 1                 | b    |
// | a c        | b      | 1                 | c    |
// | a          | b      | 1                 | a    |
// | (none)     | b      | 1                 | none |
// | a b c      | none   | 0                 | a    |
export function openOf(ids: string[], wanted: string | null, at: number): string | null {
	if (wanted !== null && ids.includes(wanted)) return wanted;
	const place = Math.min(Math.max(at, 0), ids.length - 1);
	const found = ids.at(place);
	if (found === undefined) return null;
	return found;
}

// The item `step` places from `open` in the list (1 the next, -1 the one before), held at the
// list's ends; the first when none is open.
//
// | ids    | open | step | moved |
// | ------ | ---- | ---- | ----- |
// | a b c  | a    | 1    | b     |
// | a b c  | c    | 1    | c     |
// | a b c  | a    | -1   | a     |
// | a b c  | none | 1    | a     |
export function movedFrom(ids: string[], open: string | null, step: number): string | null {
	if (open === null) return openOf(ids, null, 0);
	const at = ids.indexOf(open);
	return openOf(ids, null, at + step);
}
