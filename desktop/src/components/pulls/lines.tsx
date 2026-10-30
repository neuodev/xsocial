import { count } from "@/format";

// Lines added and removed, as GitHub writes them: "+1,861" in green, "−96" in red (DESIGN.md's
// `success` and `danger`), their thousands grouped in the computer's locale, in tabular figures
// so a column of them lines up; for a pull request's header and each changed file.
//
//   +1,861 −96
export function LinesChanged({ additions, deletions }: { additions: number; deletions: number }) {
	return (
		<span className="inline-flex gap-1 tabular-nums">
			<span className="text-success">+{count(additions)}</span>
			<span className="text-danger">−{count(deletions)}</span>
		</span>
	);
}
