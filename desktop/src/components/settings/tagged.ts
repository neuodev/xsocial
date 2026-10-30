import type { Tag } from "@/api";
import type { Loaded } from "@/hooks/command";

// The user's tags as Settings › AI lists them (tags.tsx), and what adding, editing or removing
// one does to them before the app answers: pure, so the optimistic change (AGENTS.md, React) is
// tested apart from the screen.

// What an action changes on screen before the app answers.
export type Change =
	| { kind: "add"; tag: Tag }
	| { kind: "update"; id: string; name: string; description: string }
	| { kind: "remove"; id: string };

// The id a tag added gets until the app answers with its own: "new-…", which `pending` knows.
const NEW = "new-";

// A tag as the list shows it once added, before the app has it: its name and description
// trimmed, as the app keeps them, ranked nowhere.
//
//   newTag({ name: " Job post ", description: "Hiring.", id: "1", now: 5 })
//     → { id: "new-1", name: "Job post", description: "Hiring.", priority: null, createdAt: 5 }
export function newTag({
	name,
	description,
	id,
	now,
}: {
	name: string;
	description: string;
	id: string;
	now: number;
}): Tag {
	return {
		id: `${NEW}${id}`,
		name: name.trim(),
		description: description.trim(),
		priority: null,
		createdAt: now,
	};
}

// Whether a tag shown is one just added that the app hasn't answered yet: it can't be edited or
// removed until it has its own id.
export function pending(tag: Tag): boolean {
	return tag.id.startsWith(NEW);
}

// `shown` with `made` applied, as React's `useOptimistic` applies it to each fresh answer while
// the action is pending, so it is idempotent: a tag added goes last, and only if none has its name
// yet, whatever its case (the fresh answer may hold it, as the app names a tag once); one edited
// changes in its place; one removed is gone. Nothing changes while the tags load.
//
// | shown             | made                 | result                 |
// | ----------------- | -------------------- | ---------------------- |
// | [Event]           | add Job post         | [Event, Job post]      |
// | [Event, Job post] | add job post         | [Event, Job post]      |
// | [Event, Job post] | update Event → Talk  | [Talk, Job post]       |
// | [Event, Job post] | remove Event         | [Job post]             |
export function changed(shown: Loaded<Tag[]>, made: Change): Loaded<Tag[]> {
	if (shown.state !== "ready") return shown;
	return { state: "ready", data: applied(shown.data, made) };
}

function applied(tags: Tag[], made: Change): Tag[] {
	if (made.kind === "remove") return tags.filter((tag) => tag.id !== made.id);
	if (made.kind === "update") {
		const { id, name, description } = made;
		return tags.map((tag) => (tag.id === id ? { ...tag, name, description } : tag));
	}
	if (tags.some((tag) => sameName(tag.name, made.tag.name))) return tags;
	return [...tags, made.tag];
}

// Whether two names are one tag's, as the app compares them: case and outer spaces aside.
//
//   sameName("Job post", " job POST ") → true
function sameName(a: string, b: string): boolean {
	return a.trim().toLowerCase() === b.trim().toLowerCase();
}
