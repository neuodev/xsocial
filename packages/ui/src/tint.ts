// The disc a person's initials sit on without a picture, Linear's: one of eight colours
// (styles.css, `avatar-1` to `avatar-8`), picked by who they are, so the same person always has
// the same colour, whatever screen shows them. Written out whole, as Tailwind finds classes by
// their text.
const TINTS = [
	"bg-avatar-1",
	"bg-avatar-2",
	"bg-avatar-3",
	"bg-avatar-4",
	"bg-avatar-5",
	"bg-avatar-6",
	"bg-avatar-7",
	"bg-avatar-8",
] as const;

// The disc's colour for `key` (a member's id, a person's name): its characters summed, each
// weighted by its place, wrapped into the eight.
//
//   "ab" → (97 × 1 + 98 × 2) mod 8 = 293 mod 8 = 5 → "bg-avatar-6"
//   ""   → 0 → "bg-avatar-1"
export function tintOf(key: string): (typeof TINTS)[number] {
	const tint = TINTS.at(placeOf(key));
	if (tint === undefined) return "bg-avatar-1";
	return tint;
}

// The same colour as a CSS value, for what draws in it rather than on a disc: a member's
// cursor in a shared editor (editor/field.tsx), the same as their avatar's.
//
//   "ab" → 5 → "var(--color-avatar-6)"
export function tintColorOf(key: string): string {
	return `var(--color-avatar-${placeOf(key) + 1})`;
}

// Which of the eight `key` gets, 0 to 7: its characters summed, each weighted by its place,
// `sum % 8`.
function placeOf(key: string): number {
	const sum = Array.from(key).reduce(
		(total, character, at) => total + character.charCodeAt(0) * (at + 1),
		0,
	);
	return sum % TINTS.length;
}
