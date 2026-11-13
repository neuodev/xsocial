import { Button, IconButton, Menu, Patch, Skeleton } from "@xsocial/ui";
import { Pencil, Trash2 } from "lucide-react";
import { type FormEvent, startTransition, useOptimistic, useState } from "react";

import { api, type Repository, type Status, toastFailure } from "@/api";
import { SIZES, setCodeSize, useCodeSize } from "@/code";
import { Unavailable } from "@/components/common/unavailable";
import { Block, Group, Row } from "@/components/settings/card";
import { RepositoryLayers } from "@/components/settings/layers";
import {
	changedRepositories,
	fullName,
	isPending,
	pendingRepository,
	type RepositoryChange,
} from "@/components/settings/repositories";
import { Secret } from "@/components/settings/secret";
import { type Loaded, useCommand } from "@/hooks/command";

/**
 * The longest description of a repository the API takes, in characters (core's `github`,
 * MAX_DESCRIPTION_CHARS).
 */
const MAX_DESCRIPTION = 300;

/**
 * The longest context of a repository the API takes, in characters (core's `github`,
 * MAX_CONTEXT_CHARS).
 */
const MAX_CONTEXT = 4000;

/**
 * The GitHub page: the token the agent reads the org's repositories with, which stays on
 * Xsocial's server, and the repositories it reads, each a row with what it is, edited (a block in
 * its place) or taken off from its buttons, its layers under it (the order its pull requests'
 * changed files are read in: layers.tsx); a new one is added in the last block. All of it the
 * admins' to change: the API refuses a member, with a toast.
 *
 *   Token
 *   ┌──────────────────────────────────────────────────────────────┐
 *   │ Personal access token                                         │
 *   │ A fine-grained token, read-only, on the repositories below: … │
 *   │ [github_pat_1…wXyZ                                   ] (Edit) │
 *   └──────────────────────────────────────────────────────────────┘
 *   Repositories
 *   The agent reads these when you ask about the product: …
 *   ┌──────────────────────────────────────────────────────────────┐
 *   │ acme/app                                               ✎ 🗑   │
 *   │ The desktop app and API                                       │
 *   ├──────────────────────────────────────────────────────────────┤
 *   │ Layers                                                        │
 *   │ ⠿ 1  Schema  SQL migrations under `api/migrations`        🗑   │
 *   │ [Name] [Which files it holds] (Add layer)                     │
 *   ├──────────────────────────────────────────────────────────────┤
 *   │ Add a repository                                              │
 *   │ [acme/app, or its address on github.com                     ] │
 *   │ [What it is                                                 ] │
 *   │ [What to know reading it                                    ] │
 *   │ (Add repository)                                              │
 *   └──────────────────────────────────────────────────────────────┘
 *   Pull requests
 *   ┌──────────────────────────────────────────────────────────────┐
 *   │ Code font size                                       (12px ▾) │
 *   │ ┌──────────────────────────────────────────────────────────┐ │
 *   │ │ 1  const config = {                                       │ │
 *   │ │ ▌  debug: true,                     (a sample change, at  │ │
 *   │ │ ▌4 headers: { … },                   the size picked)     │ │
 *   │ └──────────────────────────────────────────────────────────┘ │
 *   └──────────────────────────────────────────────────────────────┘
 *
 * The code font size is this window's alone (code.ts), like its theme.
 *
 * A repository added, edited or removed shows so at once (repositories.ts), held until the
 * repositories load again, which undoes what the app refused.
 */
export function Github({
	status,
	onChanged,
}: {
	status: Status;
	/** Loads the status again, once the token is saved. */
	onChanged: () => void;
}) {
	const [loaded, reload] = useCommand(api.repositories);
	const [repositories, show] = useOptimistic(loaded, withChange);

	/**
	 * Shows `shown` at once, runs `command` (a refusal a toast, then `onRefused`), then holds
	 * `shown` until the repositories have loaded again with what is true.
	 */
	const change: Change = (shown, command, onRefused) => {
		startTransition(async () => {
			show(shown);
			const done = await toastFailure(command());
			if (!done) onRefused?.();
			await reload();
		});
	};
	return (
		<>
			<Group title="Token">
				<Block
					label="Personal access token"
					help="A fine-grained token, read-only, on the repositories below: on github.com, Settings, Developer settings, Fine-grained tokens, with Contents, Issues, Metadata and Pull requests set to Read-only. It stays on Xsocial's server; the agent never sees it."
				>
					<Secret
						label="GitHub personal access token"
						hint={status.githubTokenHint}
						placeholder="github_pat_11ABCDEFG0aBcDeFgHiJkLmNoPqRsTuVwXyZ"
						save={api.setGithubToken}
						onSaved={onChanged}
					/>
				</Block>
			</Group>
			<Group
				title="Repositories"
				help="The agent reads these when you ask about the product: what shipped last week, how a feature works, what to post about. It only reads; it never changes anything on GitHub."
			>
				<RepositoryList repositories={repositories} change={change} />
				<AddRepository change={change} />
			</Group>
			<Group title="Pull requests">
				<Row label="Code font size" help="How big a pull request's code is, in pixels.">
					<CodeSize />
				</Row>
				<Block>
					<div className="overflow-hidden rounded-card border border-code-edge">
						<Patch patch={SAMPLE} language="typescript" />
					</div>
				</Block>
			</Group>
		</>
	);
}

/**
 * A change shown under the code font size, as Linear's settings show one, for the size picked to
 * be seen on real code: a pull request's patch, drawn as a pull request's page draws it.
 */
const SAMPLE = [
	"@@ -1,8 +1,9 @@",
	" const config = {",
	'   apiUrl: "https://api.example.com",',
	"   timeout: 5000,",
	"-  debug: true,",
	'+  headers: { "Content-Type": "application/json" },',
	" };",
	"-async function fetchUser(id: string): Promise<User> {",
	"-  const url = `${config.apiUrl}/users/${id}`;",
	"+async function fetchUser(id: string): Promise<User | null> {",
	"+  const url = `${config.apiUrl}/v2/users/${id}`;",
	"   const res = await fetch(url);",
	"+  return res.ok ? res.json() : null;",
].join("\n");

/**
 * Shows a change to the repositories at once (`shown`) and runs its command, `onRefused` called
 * if the app refuses it.
 *
 *   change({ kind: "removed", name }, () => api.removeRepository(name));
 */
type Change = (
	shown: RepositoryChange,
	command: () => Promise<unknown>,
	onRefused?: () => void,
) => void;

/** The repositories loaded with `change` shown on them; still loading or failed, as they are. */
function withChange(
	repositories: Loaded<Repository[]>,
	change: RepositoryChange,
): Loaded<Repository[]> {
	if (repositories.state !== "ready") return repositories;
	return { state: "ready", data: changedRepositories(repositories.data, change) };
}

/** Each code font size offered, Linear's: "10px" to "24px". */
const SIZE_OPTIONS = SIZES.map((size) => ({ value: String(size), label: `${size}px` }));

/**
 * The code's font size as a menu of every size, the chosen one checked; it applies at once and
 * holds for the next launch (code.ts). Only this window's.
 */
function CodeSize() {
	const size = useCodeSize();
	return (
		<Menu
			aria-label="Code font size"
			value={String(size)}
			options={SIZE_OPTIONS}
			onChange={(picked) => setCodeSize(Number(picked))}
		/>
	);
}

/**
 * The org's repositories, a row each: a skeleton while they load, a note when they could not be
 * (its toast says why), and an example of one to add while there are none.
 */
function RepositoryList({
	repositories,
	change,
}: {
	repositories: Loaded<Repository[]>;
	change: Change;
}) {
	if (repositories.state === "loading") {
		return (
			<Block>
				<Skeleton className="h-16 w-full" label="Loading the repositories" />
			</Block>
		);
	}
	if (repositories.state === "failed") {
		return (
			<Block>
				<Unavailable what="the repositories" />
			</Block>
		);
	}
	if (repositories.data.length === 0) {
		return (
			<Block>
				<p className="text-body-sm text-mute">
					No repositories yet. Add the one your product is made in, e.g. acme/app: the desktop app
					and its API.
				</p>
			</Block>
		);
	}
	return (
		<>
			{repositories.data.map((repository) => (
				<RepositoryItem key={repository.id} repository={repository} change={change} />
			))}
		</>
	);
}

/**
 * A repository as a row, its name and what it is, with edit and remove buttons, its layers in a
 * block under it (layers.tsx); while editing, its form, as a block in its place. One just added,
 * not saved yet, is its row alone: its layers and buttons need it saved.
 */
function RepositoryItem({ repository, change }: { repository: Repository; change: Change }) {
	const [editing, setEditing] = useState(false);
	const name = fullName(repository);
	if (isPending(repository)) return <Row label={name} help={repository.description} />;
	if (editing) {
		return (
			<EditRepository repository={repository} change={change} onDone={() => setEditing(false)} />
		);
	}
	return (
		<>
			<Row label={name} help={repository.description}>
				<IconButton
					label={`Edit ${name}`}
					icon={<Pencil aria-hidden="true" className="size-4" />}
					onClick={() => setEditing(true)}
				/>
				<IconButton
					label={`Remove ${name}`}
					hint="The agent no longer reads it. Nothing changes on GitHub."
					icon={<Trash2 aria-hidden="true" className="size-4" />}
					onClick={() => change({ kind: "removed", name }, () => api.removeRepository(name))}
				/>
			</Row>
			<RepositoryLayers repository={name} />
		</>
	);
}

/**
 * What is said of a repository, its context blank when there is none. Saved, the row shows it at
 * once, in the form's place; refused, a toast says why and the row shows what is saved.
 */
function EditRepository({
	repository,
	change,
	onDone,
}: {
	repository: Repository;
	change: Change;
	/** Closes the form, the row back in its place. */
	onDone: () => void;
}) {
	const name = fullName(repository);
	const [description, setDescription] = useState(repository.description);
	const [context, setContext] = useState(() => contextField(repository));

	/** Closes the form and shows the repository as edited at once, then saves it. */
	function save(event: FormEvent) {
		event.preventDefault();
		onDone();
		change({ kind: "edited", name, description, context: contextOf(context) }, () =>
			api.updateRepository({ repository: name, description, context }),
		);
	}

	return (
		<Block label={`Edit ${name}`}>
			<form onSubmit={save} className="flex flex-col gap-2">
				<DescribingFields
					description={description}
					context={context}
					onDescription={setDescription}
					onContext={setContext}
				/>
				<div className="flex gap-2">
					<Button variant="primary" type="submit" disabled={description.trim() === ""}>
						Save
					</Button>
					<Button variant="ghost" onClick={onDone}>
						Cancel
					</Button>
				</div>
			</form>
		</Block>
	);
}

/**
 * What the context field holds to edit a repository: its context, or nothing to write over when
 * it has none, a blank field saving it as none again.
 */
function contextField(repository: Repository): string {
	if (repository.context === null) return "";
	return repository.context;
}

/** What the context field holds once saved: none while blank. */
function contextOf(field: string): string | null {
	if (field.trim() === "") return null;
	return field;
}

/**
 * The last block: a repository's name or address, what it is and what to know reading it. Added,
 * it is listed at once and the fields clear; refused, they fill again with what was written.
 */
function AddRepository({ change }: { change: Change }) {
	const [repository, setRepository] = useState("");
	const [description, setDescription] = useState("");
	const [context, setContext] = useState("");

	/** Fills the fields with `typed`, emptied with ""s. */
	function fill(typed: { repository: string; description: string; context: string }) {
		setRepository(typed.repository);
		setDescription(typed.description);
		setContext(typed.context);
	}

	/**
	 * Lists the repository at once, under a stand-in id, and clears the fields, then adds it;
	 * refused, the fields fill again with what was typed.
	 */
	function add(event: FormEvent) {
		event.preventDefault();
		const typed = { repository, description, context };
		const pending = pendingRepository({
			typed: repository,
			description,
			context: contextOf(context),
			at: Date.now(),
		});
		fill({ repository: "", description: "", context: "" });
		change(
			{ kind: "added", repository: pending },
			() => api.addRepository(typed),
			() => fill(typed),
		);
	}

	/** Whether there is enough to add: a name or address, and what it is. */
	const complete = repository.trim() !== "" && description.trim() !== "";
	return (
		<Block label="Add a repository">
			<form onSubmit={add} className="flex flex-col gap-2">
				<input
					aria-label="Repository"
					type="text"
					value={repository}
					placeholder="acme/app, or its address on github.com"
					onChange={(event) => setRepository(event.currentTarget.value)}
					className="h-8 rounded-sm border border-hairline bg-canvas-elevated px-3 font-mono text-body-md text-ink placeholder:text-faint"
				/>
				<DescribingFields
					description={description}
					context={context}
					onDescription={setDescription}
					onContext={setContext}
				/>
				<div>
					<Button variant="ghost" type="submit" disabled={!complete}>
						Add repository
					</Button>
				</div>
			</form>
		</Block>
	);
}

/**
 * The fields that say what a repository is (a line, at most `MAX_DESCRIPTION` characters) and
 * what to know reading it (a few lines, at most `MAX_CONTEXT`), shared by adding and editing.
 */
function DescribingFields({
	description,
	context,
	onDescription,
	onContext,
}: {
	/** What it is, as typed. */
	description: string;
	/** What to know reading it, as typed; blank for none. */
	context: string;
	/** Takes what it is, as typed. */
	onDescription: (description: string) => void;
	/** Takes what to know reading it, as typed. */
	onContext: (context: string) => void;
}) {
	return (
		<>
			<input
				aria-label="What the repository is"
				dir="auto"
				type="text"
				maxLength={MAX_DESCRIPTION}
				value={description}
				placeholder="What it is, e.g. The desktop app and its API"
				onChange={(event) => onDescription(event.currentTarget.value)}
				className="h-8 rounded-sm border border-hairline bg-canvas-elevated px-3 text-body-md text-ink placeholder:text-faint"
			/>
			<textarea
				aria-label="What to know when reading it"
				dir="auto"
				rows={3}
				maxLength={MAX_CONTEXT}
				value={context}
				placeholder="What to know when reading it (optional), e.g. Features ship as pull requests merged into main; releases are tagged v2.3.0; skip chore and ci pull requests."
				onChange={(event) => onContext(event.currentTarget.value)}
				className="rounded-sm border border-hairline bg-canvas-elevated p-3 text-body-md text-ink placeholder:text-faint"
			/>
		</>
	);
}
