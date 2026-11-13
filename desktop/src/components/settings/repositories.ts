import type { Repository } from "@/api";

// One change to the org's repositories, as it shows at once while the app answers (github.tsx):
// one added, one's description and context edited, or one removed (by its full name, "acme/app").
export type RepositoryChange =
	| { kind: "added"; repository: Repository }
	| { kind: "edited"; name: string; description: string; context: string | null }
	| { kind: "removed"; name: string };

// The repositories as `change` leaves them: one added goes last, one edited keeps its place.
//
//   [acme/app] + added acme/www                → [acme/app, acme/www]
//   [acme/app "API"] + edited acme/app "App"   → [acme/app "App"]
//   [acme/app, acme/www] + removed acme/app    → [acme/www]
export function changedRepositories(
	repositories: Repository[],
	change: RepositoryChange,
): Repository[] {
	if (change.kind === "added") return [...repositories, change.repository];
	if (change.kind === "removed") {
		return repositories.filter((repository) => fullName(repository) !== change.name);
	}
	return repositories.map((repository) => {
		if (fullName(repository) !== change.name) return repository;
		return { ...repository, description: change.description, context: change.context };
	});
}

// A repository's name as GitHub writes it, and as the commands take it: "acme/app".
export function fullName(repository: Repository): string {
	return `${repository.owner}/${repository.name}`;
}

// A repository just added, under a stand-in id ("pending:<at>") until its own comes back with
// the reload: its owner and name read from what was typed, a name or an address, as the app
// reads them (its last two parts).
//
//   "acme/app"                          → acme / app
//   "https://github.com/acme/app/"      → acme / app
export function pendingRepository({
	typed,
	description,
	context,
	at,
}: {
	typed: string;
	description: string;
	context: string | null;
	at: number;
}): Repository {
	const parts = typed
		.trim()
		.split("/")
		.filter((part) => part !== "");
	return {
		id: `pending:${at}`,
		owner: lastOf(parts, 2),
		name: lastOf(parts, 1),
		description,
		context,
		createdAt: at,
		updatedAt: at,
	};
}

// Whether `repository` is one just added, not yet saved: shown alone, without its layers or
// buttons, which need it saved.
export function isPending(repository: Repository): boolean {
	return repository.id.startsWith("pending:");
}

// The part `from` places from the end (1 the last), or nothing.
function lastOf(parts: string[], from: number): string {
	const part = parts.at(-from);
	if (part === undefined) return "";
	return part;
}
