import type { Knowledge, Link } from "@/api";
import type { Loaded } from "@/hooks/command";

// What the AI engine knows about the user as Settings › AI lists it (knowledge.tsx), and what
// removing a folder, a file or a link, or adding a link, does to it before the app answers: pure,
// so the optimistic change (AGENTS.md, React) is tested apart from the screen. Adding a folder or
// files is not here: they are picked in the system's own dialog, so nothing is known of them
// until the app answers.

// What an action changes on screen before the app answers.
export type Change =
	| { kind: "remove-folder"; path: string }
	| { kind: "remove-file"; name: string }
	| { kind: "add-link"; link: Link }
	| { kind: "remove-link"; id: string };

// The id a link added gets until the app answers with its own: "new-…", which `pending` knows.
const NEW = "new-";

// A link as the list shows it once added, before the app has fetched its page: no title yet, so
// it shows by its address, its address trimmed as the app keeps it, and no saved file (the list
// never shows one).
//
//   newLink({ url: " https://jane.example ", id: "1", now: 5 })
//     → { id: "new-1", url: "https://jane.example", title: null, file: "", fetchedAt: 5, createdAt: 5 }
export function newLink({ url, id, now }: { url: string; id: string; now: number }): Link {
	return {
		id: `${NEW}${id}`,
		url: url.trim(),
		title: null,
		file: "",
		fetchedAt: now,
		createdAt: now,
	};
}

// Whether a link shown is one just added that the app is still fetching: it can't be fetched
// again or removed until it has its own id.
export function pending(link: Link): boolean {
	return link.id.startsWith(NEW);
}

// `shown` with `made` applied, as React's `useOptimistic` applies it to each fresh answer while
// the action is pending, so it is idempotent: a link added goes last, and only if none has its
// address yet (the fresh answer may hold it); what is removed is gone. Nothing changes while it
// loads.
//
// | shown links    | made                    | result links   |
// | -------------- | ----------------------- | -------------- |
// | [a.example]    | add-link b.example      | [a, b.example] |
// | [a, b.example] | add-link b.example      | [a, b.example] |
// | [a, b.example] | remove-link a.example's | [b.example]    |
export function changed(shown: Loaded<Knowledge>, made: Change): Loaded<Knowledge> {
	if (shown.state !== "ready") return shown;
	return { state: "ready", data: applied(shown.data, made) };
}

function applied(knowledge: Knowledge, made: Change): Knowledge {
	if (made.kind === "remove-folder") {
		return { ...knowledge, folders: knowledge.folders.filter((each) => each.path !== made.path) };
	}
	if (made.kind === "remove-file") {
		return { ...knowledge, files: knowledge.files.filter((each) => each.name !== made.name) };
	}
	if (made.kind === "remove-link") {
		return { ...knowledge, links: knowledge.links.filter((each) => each.id !== made.id) };
	}
	if (knowledge.links.some((each) => each.url === made.link.url)) return knowledge;
	return { ...knowledge, links: [...knowledge.links, made.link] };
}
