import { Button, IconButton, Menu, Patch, Skeleton } from "@xsocial/ui";
import { Pencil, Trash2 } from "lucide-react";
import { type FormEvent, useState } from "react";

import { api, attempt, type Repository, type Status } from "@/api";
import { SIZES, setCodeSize, useCodeSize } from "@/code";
import { Unavailable } from "@/components/common/unavailable";
import { Block, Group, Row } from "@/components/settings/card";
import { RepositoryLayers } from "@/components/settings/layers";
import { Secret } from "@/components/settings/secret";
import { type Loaded, useCommand } from "@/hooks/command";

// The longest description and context of a repository the API takes (core's `github`,
// MAX_DESCRIPTION_CHARS and MAX_CONTEXT_CHARS).
const MAX_DESCRIPTION = 300;
const MAX_CONTEXT = 4000;

// The GitHub page: the token the agent reads the org's repositories with, which stays on
// Xsocial's server, and the repositories it reads, each a row with what it is, edited (a block in
// its place) or taken off from its buttons, its layers under it (the order its pull requests'
// changed files are read in: layers.tsx); a new one is added in the last block. All of it the
// admins' to change: the API refuses a member, with a toast.
//
//   Token
//   ┌──────────────────────────────────────────────────────────────┐
//   │ Personal access token                                         │
//   │ A fine-grained token, read-only, on the repositories below: … │
//   │ [github_pat_1…wXyZ                                   ] (Edit) │
//   └──────────────────────────────────────────────────────────────┘
//   Repositories
//   The agent reads these when you ask about the product: …
//   ┌──────────────────────────────────────────────────────────────┐
//   │ acme/app                                               ✎ 🗑   │
//   │ The desktop app and API                                       │
//   ├──────────────────────────────────────────────────────────────┤
//   │ Layers                                                        │
//   │ ⠿ 1  Schema  SQL migrations under `api/migrations`        🗑   │
//   │ [Name] [Which files it holds] (Add layer)                     │
//   ├──────────────────────────────────────────────────────────────┤
//   │ Add a repository                                              │
//   │ [acme/app, or its address on github.com                     ] │
//   │ [What it is                                                 ] │
//   │ [What to know reading it                                    ] │
//   │ (Add repository)                                              │
//   └──────────────────────────────────────────────────────────────┘
//   Pull requests
//   ┌──────────────────────────────────────────────────────────────┐
//   │ Code font size                                       (12px ▾) │
//   │ ┌──────────────────────────────────────────────────────────┐ │
//   │ │ 1  const config = {                                       │ │
//   │ │ ▌  debug: true,                     (a sample change, at  │ │
//   │ │ ▌4 headers: { … },                   the size picked)     │ │
//   │ └──────────────────────────────────────────────────────────┘ │
//   └──────────────────────────────────────────────────────────────┘
//
// The code font size is this window's alone (code.ts), like its theme.
export function Github({ status, onChanged }: { status: Status; onChanged: () => void }) {
	const [repositories] = useCommand(api.repositories);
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
				<RepositoryList repositories={repositories} />
				<AddRepository />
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

// A change shown under the code font size, as Linear's settings show one, for the size picked to
// be seen on real code: a pull request's patch, drawn as a pull request's page draws it.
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

// Each code font size offered, Linear's: "10px" to "24px".
const SIZE_OPTIONS = SIZES.map((size) => ({ value: String(size), label: `${size}px` }));

// The code's font size as a menu of every size, the chosen one checked; it applies at once and
// holds for the next launch (code.ts). Only this window's.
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

function RepositoryList({ repositories }: { repositories: Loaded<Repository[]> }) {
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
				<RepositoryItem key={repository.id} repository={repository} />
			))}
		</>
	);
}

// A repository's name as GitHub writes it, and as the commands take it: "acme/app".
function fullName(repository: Repository): string {
	return `${repository.owner}/${repository.name}`;
}

// A repository as a row, its name and what it is, with edit and remove buttons, its layers in a
// block under it (layers.tsx); while editing, its form, as a block in its place.
function RepositoryItem({ repository }: { repository: Repository }) {
	const [editing, setEditing] = useState(false);
	const name = fullName(repository);
	if (editing) return <EditRepository repository={repository} onDone={() => setEditing(false)} />;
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
					onClick={() => attempt(() => api.removeRepository(name))}
				/>
			</Row>
			<RepositoryLayers repository={name} />
		</>
	);
}

// What is said of a repository, its context blank when there is none.
function EditRepository({ repository, onDone }: { repository: Repository; onDone: () => void }) {
	const name = fullName(repository);
	const [description, setDescription] = useState(repository.description);
	const [context, setContext] = useState(() => contextField(repository));

	async function save(event: FormEvent) {
		event.preventDefault();
		const saved = await attempt(() =>
			api.updateRepository({ repository: name, description, context }),
		);
		if (saved) onDone();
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

// What the context field holds to edit a repository: its context, or nothing to write over when
// it has none, a blank field saving it as none again.
function contextField(repository: Repository): string {
	if (repository.context === null) return "";
	return repository.context;
}

function AddRepository() {
	const [repository, setRepository] = useState("");
	const [description, setDescription] = useState("");
	const [context, setContext] = useState("");

	async function add(event: FormEvent) {
		event.preventDefault();
		if (!(await attempt(() => api.addRepository({ repository, description, context })))) return;
		setRepository("");
		setDescription("");
		setContext("");
	}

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

function DescribingFields({
	description,
	context,
	onDescription,
	onContext,
}: {
	description: string;
	context: string;
	onDescription: (description: string) => void;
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
