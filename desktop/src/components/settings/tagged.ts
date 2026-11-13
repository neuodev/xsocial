import type { Loaded } from "@/hooks/command";

/**
 * A set of tags as Settings › AI lists it (tags.tsx): the activities' tags, the leads' or the
 * companies', and what adding, editing or removing one does to them before the app answers:
 * pure, so the optimistic change (AGENTS.md, React) is tested apart from the screen. Every set's
 * tags are a name and what it means, which is all a change touches (`Named`).
 */

/** What every set's tag has, and all a change reads or writes. */
export type Named = { id: string; name: string; description: string };

/** What an action changes on screen before the app answers, to a tag of any set. */
export type Change<T extends Named = Named> =
	| { kind: "add"; tag: T }
	| { kind: "update"; id: string; name: string; description: string }
	| { kind: "remove"; id: string };

/** The id a tag added gets until the app answers with its own: "new-…", which `pending` knows. */
const NEW = "new-";

/** What was typed for a new tag, and its id until the app answers. */
export type Typed = { name: string; description: string; id: string };

/**
 * A tag of any set as the list shows it once added, before the app has it: its name and
 * description trimmed, as the app keeps them, its id marked pending.
 *
 *   newTag({ name: " Job post ", description: "Hiring.", id: "1" })
 *     → { id: "new-1", name: "Job post", description: "Hiring." }
 */
export function newTag(typed: Typed): Named {
	return {
		id: `${NEW}${typed.id}`,
		name: typed.name.trim(),
		description: typed.description.trim(),
	};
}

/**
 * Whether a tag shown is one just added that the app hasn't answered yet: it can't be edited or
 * removed until it has its own id.
 */
export function pending(tag: Named): boolean {
	return tag.id.startsWith(NEW);
}

/**
 * `shown` with `made` applied, as React's `useOptimistic` applies it to each fresh answer while
 * the action is pending, so it is idempotent: a tag added goes last, and only if none has its name
 * yet, whatever its case (the fresh answer may hold it, as the app names a tag once); one edited
 * changes in its place; one removed is gone. Nothing changes while the tags load.
 *
 * | shown             | made                 | result                 |
 * | ----------------- | -------------------- | ---------------------- |
 * | [Event]           | add Job post         | [Event, Job post]      |
 * | [Event, Job post] | add job post         | [Event, Job post]      |
 * | [Event, Job post] | update Event → Talk  | [Talk, Job post]       |
 * | [Event, Job post] | remove Event         | [Job post]             |
 */
export function changed<T extends Named>(shown: Loaded<T[]>, made: Change<T>): Loaded<T[]> {
	if (shown.state !== "ready") return shown;
	return { state: "ready", data: applied(shown.data, made) };
}

/** `tags` with `made` applied (`changed`). */
function applied<T extends Named>(tags: T[], made: Change<T>): T[] {
	if (made.kind === "remove") return tags.filter((tag) => tag.id !== made.id);
	if (made.kind === "update") return tags.map((tag) => edited(tag, made));
	if (tags.some((tag) => sameName(tag.name, made.tag.name))) return tags;
	return [...tags, made.tag];
}

/** `tag` with an edit's name and description, when the edit is its; as it was otherwise. */
function edited<T extends Named>(tag: T, edit: { id: string; name: string; description: string }) {
	if (tag.id !== edit.id) return tag;
	return { ...tag, name: edit.name, description: edit.description };
}

/**
 * Whether two names are one tag's, as the app compares them: case and outer spaces aside.
 *
 *   sameName("Job post", " job POST ") → true
 */
function sameName(a: string, b: string): boolean {
	return a.trim().toLowerCase() === b.trim().toLowerCase();
}
