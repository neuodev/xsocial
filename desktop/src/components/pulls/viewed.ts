// The files the member marked viewed on a pull request's page, as Zed's tree ticks them: a file
// ticked once viewed; a folder ticked once every file under it is, partly (a dash) while only
// some are; ticking a folder marks every file under it, unticking unmarks them. Pure, so the
// optimistic change (AGENTS.md, React) is tested apart from the page.

// What a press asks: the files to mark, and whether viewed or not.
export type Marking = { paths: string[]; viewed: boolean };

// The viewed files once `marking` is done, in their order, the newly viewed after.
//
//   [a] + mark [b, a] viewed → [a, b];  [a, b] + unmark [a] → [b]
export function marked(viewed: string[], marking: Marking): string[] {
	if (!marking.viewed) return viewed.filter((path) => !marking.paths.includes(path));
	const added = marking.paths.filter((path) => !viewed.includes(path));
	return [...viewed, ...added];
}

// A box for the files at `paths`: ticked once all are viewed, partly while some are.
//
// | viewed of them | checked | partly |
// | -------------- | ------- | ------ |
// | all            | yes     | no     |
// | some           | no      | yes    |
// | none           | no      | no     |
export function boxOf(paths: string[], viewed: Set<string>): { checked: boolean; partly: boolean } {
	const seen = paths.filter((path) => viewed.has(path)).length;
	const all = paths.length > 0 && seen === paths.length;
	return { checked: all, partly: seen > 0 && !all };
}

// What pressing the box for the files at `paths` asks: all viewed unless all are already, then
// none, as Zed's folder box does.
export function pressOf(paths: string[], viewed: Set<string>): Marking {
	return { paths, viewed: !boxOf(paths, viewed).checked };
}
