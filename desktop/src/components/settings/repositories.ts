import { RepositoryIdSchema } from "@xsocial/common";

import type { Repository } from "@/api";

/**
 * One change to the org's repositories, as it shows at once while the app answers (github.tsx):
 * one added, one's description and context edited, or one removed (by its full name, "acme/app").
 */
export type RepositoryChange =
	| {
			kind: "added";
			/** The repository added, under a stand-in id until it is saved (`pendingRepository`). */
			repository: Repository;
	  }
	| {
			kind: "edited";
			/** The repository edited, by its full name: "acme/app". */
			name: string;
			/** What it is, as now written: "The desktop app and its API". */
			description: string;
			/** What to know reading it, as now written; null for none. */
			context: string | null;
	  }
	| {
			kind: "removed";
			/** The repository removed, by its full name: "acme/app". */
			name: string;
	  };

/** What a stand-in id starts with, before the time it was added at: "pending:1700000000000". */
const PENDING_PREFIX = "pending:";

/** Where the owner is in what was typed, from the end: second to last, "acme" in "acme/app". */
const OWNER_FROM_END = 2;

/** Where the name is in what was typed, from the end: last, "app" in "acme/app". */
const NAME_FROM_END = 1;

/**
 * The repositories as `change` leaves them: one added goes last, one edited keeps its place.
 *
 *   [acme/app] + added acme/www                → [acme/app, acme/www]
 *   [acme/app "API"] + edited acme/app "App"   → [acme/app "App"]
 *   [acme/app, acme/www] + removed acme/app    → [acme/www]
 */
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

/** A repository's name as GitHub writes it, and as the commands take it: "acme/app". */
export function fullName(repository: Repository): string {
	return `${repository.owner}/${repository.name}`;
}

/**
 * A repository just added, under a stand-in id ("pending:<at>") until its own comes back with
 * the reload: its owner and name read from what was typed, a name or an address, as the app
 * reads them (its last two parts).
 *
 *   "acme/app"                          → acme / app
 *   "https://github.com/acme/app/"      → acme / app
 */
export function pendingRepository({
	typed,
	description,
	context,
	at,
}: {
	/** What was typed: a name, "acme/app", or an address, "https://github.com/acme/app/". */
	typed: string;
	/** What it is, as written. */
	description: string;
	/** What to know reading it, as written; null for none. */
	context: string | null;
	/** When it was added, in milliseconds since the epoch: its stand-in id and its dates. */
	at: number;
}): Repository {
	/**
	 * What was typed, cut at its slashes, blanks dropped:
	 *
	 *   "https://github.com/acme/app/" → [https:, github.com, acme, app]
	 */
	const parts = typed
		.trim()
		.split("/")
		.filter((part) => part !== "");
	return {
		id: RepositoryIdSchema.parse(`${PENDING_PREFIX}${at}`),
		owner: lastOf(parts, OWNER_FROM_END),
		name: lastOf(parts, NAME_FROM_END),
		description,
		context,
		createdAt: at,
		updatedAt: at,
	};
}

/**
 * Whether `repository` is one just added, not yet saved: shown alone, without its layers or
 * buttons, which need it saved.
 */
export function isPending(repository: Repository): boolean {
	return repository.id.startsWith(PENDING_PREFIX);
}

/**
 * The part `from` places from the end (1 the last), or nothing.
 *
 *   [acme, app], 2 → "acme"
 *   [app], 2       → ""
 */
function lastOf(parts: string[], from: number): string {
	const part = parts.at(-from);
	if (part === undefined) return "";
	return part;
}
