import type { Hunk, HunkLine } from "@xsocial/common";
import { cx } from "class-variance-authority";

// An agent's edit to a text, as Zed shows one in its agent panel: each change (a hunk) the
// lines it touched, those taken out washed red with a −, those put in washed green with a +,
// a little of what is around them plain, hunks apart by a hairline. A text is prose (a post, a
// description), so it wraps in the body's type rather than code's, each line in its own
// direction (an Arabic line from the right).
//
//     We remind them to
//   − start them.
//   + start and submit.
//     Then two
//   ─────
//     …
export function Diff({ hunks }: { hunks: Hunk[] }) {
	return (
		<div className="ms-5 overflow-hidden rounded-sm border border-hairline bg-canvas-elevated">
			{hunks.map((hunk) => (
				<Change key={hunk.line} hunk={hunk} />
			))}
		</div>
	);
}

// One hunk's lines, under the one before it after a hairline.
function Change({ hunk }: { hunk: Hunk }) {
	return (
		<div className="border-hairline border-t py-1 first:border-t-0">
			{keyed(hunk.lines).map(({ key, line }) => (
				<Row key={key} line={line} />
			))}
		</div>
	);
}

// A line of a hunk: its sign in a narrow gutter, its text wrapping, its wash by its kind. An
// empty line keeps a line's height.
function Row({ line }: { line: HunkLine }) {
	return (
		<div className={cx("flex gap-2 px-2 text-body-sm", WASH[line.kind])}>
			<span aria-hidden="true" className="w-3 shrink-0 select-none text-mute">
				{SIGN[line.kind]}
			</span>
			<span className="sr-only">{SPOKEN[line.kind]}</span>
			<span dir="auto" className="min-h-4 min-w-0 flex-1 whitespace-pre-wrap break-words text-ink">
				{line.text}
			</span>
		</div>
	);
}

const WASH: Record<HunkLine["kind"], string> = {
	same: "",
	removed: "bg-removed",
	added: "bg-added",
};
const SIGN: Record<HunkLine["kind"], string> = { same: "", removed: "−", added: "+" };
// What a screen reader says before each changed line, as the signs are hidden from it.
const SPOKEN: Record<HunkLine["kind"], string> = { same: "", removed: "Removed:", added: "Added:" };

// Each line with a key steady across renders: its kind and its place among the lines of that
// kind ("same:0", "removed:0", "added:0", "same:1"), as two lines may read alike.
function keyed(lines: HunkLine[]): { key: string; line: HunkLine }[] {
	const counted: Record<HunkLine["kind"], number> = { same: 0, removed: 0, added: 0 };
	return lines.map((line) => {
		const at = counted[line.kind];
		counted[line.kind] = at + 1;
		return { key: `${line.kind}:${at}`, line };
	});
}
