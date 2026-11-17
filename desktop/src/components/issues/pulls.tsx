import { type Found, IconButton, Lookup, Skeleton, Tooltip } from "@xsocial/ui";
import {
	GitMerge,
	GitPullRequest,
	GitPullRequestClosed,
	GitPullRequestDraft,
	X,
} from "lucide-react";
import { startTransition, useOptimistic } from "react";

import { api, type Issue, type Pull, type PullState, toastFailure } from "@/api";
import {
	type Change,
	changed,
	keyOf,
	type Line,
	type Shown,
	shownOf,
} from "@/components/issues/linked";
import { shortDate } from "@/format";
import { useCommand } from "@/hooks/command";
import { toast } from "@/toasts";

// The pull requests carrying an issue out (docs/pulls.md, §6.3), the value of its Properties
// card's "PRs" field (page.tsx, sidebar.tsx's `Field`), each read live from GitHub by the app: a
// line each, its state's icon and its full name ("neuodev/xhire#75"), its title on hover,
// opening its own page with its changed files (components/pulls/), unlinked by the × on hover;
// then "Add pull request", Linear's search menu (`Lookup`) over the org's listed repositories'
// pull requests, latest updated first, searched as you type.
//
//   PRs   ⎇ neuodev/xhire#75                 ×
//         ⎌ neuodev/www#7
//         ⎇ Add pull request
//         The org has no GitHub token yet: …
//
// Linking and unlinking are optimistic (AGENTS.md, React): the line comes or goes at once, the
// app is asked, and the change holds until the links load again; a refusal is said in a toast,
// and the reload puts back what is true.
export function IssuePulls({ issue, onOpen }: { issue: Issue; onOpen: (line: Line) => void }) {
	const [links, reload] = useCommand(() => api.issuePulls(issue.id), issue.id, {
		topics: ["issues", "settings"],
	});
	const [shown, change] = useOptimistic(shownOf(links), changed);

	// Shows `made` at once, runs `command` (its failure a toast), then holds `made` until the
	// links have loaded again with what is true.
	function act(made: Change, command: () => Promise<unknown>) {
		startTransition(async () => {
			change(made);
			await toastFailure(command());
			await reload();
		});
	}
	function link(pull: Pull) {
		const asked = { key: issue.id, repositoryId: pull.repositoryId, number: pull.number };
		act({ kind: "link", pull }, () => api.linkPull(asked));
	}
	function unlink(line: Line) {
		const asked = { key: issue.id, repositoryId: line.repositoryId, number: line.number };
		act({ kind: "unlink", key: keyOf(line) }, () => api.unlinkPull(asked));
	}

	return (
		<div className="flex min-w-0 flex-1 flex-col">
			<Links shown={shown} onOpen={onOpen} onUnlink={unlink} />
			<AddPull linked={linkedOf(shown)} onPick={link} />
		</div>
	);
}

// What a link's line does: open its page, or unlink it.
type Acting = { onOpen: (line: Line) => void; onUnlink: (line: Line) => void };

// The links while they load, a line in their shape; nothing once they couldn't be (the toast
// says why); then each link, and why GitHub couldn't be asked, if it couldn't.
function Links({ shown, onOpen, onUnlink }: { shown: Shown } & Acting) {
	if (shown.state === "loading") return <LineSkeleton />;
	if (shown.state === "failed") return null;
	return (
		<>
			<ul aria-label="Its pull requests" className="flex flex-col">
				{shown.data.lines.map((line) => (
					<PullLine key={keyOf(line)} link={line} onOpen={onOpen} onUnlink={onUnlink} />
				))}
			</ul>
			<Problem problem={shown.data.problem} />
		</>
	);
}

// One link: the PR's state and full name, its title in a tooltip on hover (or that GitHub can't
// see it), opening its page; unlinked by the × shown on hover.
function PullLine({ link, onOpen, onUnlink }: { link: Line } & Acting) {
	return (
		<li className="group/pull flex h-8 items-center gap-1 rounded-sm hover:bg-hairline-soft">
			<Tooltip label={titleOf(link)} hint={hintOf(link)}>
				<button
					type="button"
					onClick={() => onOpen(link)}
					className="flex h-8 min-w-0 flex-1 cursor-pointer items-center gap-2 px-2 text-start"
				>
					<StateIcon state={stateOf(link)} />
					<span className="truncate text-body-sm text-ink tabular-nums">{nameOf(link)}</span>
				</button>
			</Tooltip>
			<span className="pe-1 opacity-0 transition-opacity group-focus-within/pull:opacity-100 group-hover/pull:opacity-100">
				<IconButton
					label="Unlink this pull request"
					size="sm"
					icon={<X aria-hidden="true" className="size-3.5" />}
					onClick={() => onUnlink(link)}
				/>
			</span>
		</li>
	);
}

// "Add pull request", the menu searching the org's repositories' pull requests: each with its
// state, full name, title, and who opened it and when it was last updated; one the issue links
// to already shown, marked "Linked", and not picked again. Picking one links it, its line
// showing at once.
function AddPull({ linked, onPick }: { linked: string[]; onPick: (pull: Pull) => void }) {
	return (
		<Lookup
			look="row"
			aria-label="Add pull request"
			placeholder="Link a pull request…"
			trigger={<AddLabel />}
			load={(search, cursor) =>
				api.searchPulls({ search: searchOf(search), repositoryId: null }, cursor)
			}
			foundOf={(pull) => foundOf(pull, linked)}
			onPick={onPick}
			report={toast}
			empty="No pull request matches."
		/>
	);
}

// The add line's look, as "Add parent" and "Add ideas" read: the icon, then the words in grey.
function AddLabel() {
	return (
		<>
			<GitPullRequest aria-hidden="true" className="size-3.5 shrink-0 text-body" />
			<span className="text-mute">Add pull request</span>
		</>
	);
}

// Why GitHub couldn't be asked ("The org has no GitHub token yet: …"); nothing when it could.
function Problem({ problem }: { problem: string | null }) {
	if (problem === null) return null;
	return <p className="px-2 py-1 text-body-sm text-mute">{problem}</p>;
}

// A line in the shape of a link, while they load.
function LineSkeleton() {
	return (
		<div className="flex h-8 items-center px-2">
			<Skeleton className="h-4 w-40" label="Loading the pull requests" />
		</div>
	);
}

// A PR's state as GitHub draws it, 14px, in GitHub's colours (DESIGN.md's `pull-*` tokens), so
// each state reads at a glance as it does on GitHub. A PR GitHub can't see (`null`) is the plain
// shape, in grey.
//
// | state  | shape                    | colour      |
// | ------ | ------------------------ | ----------- |
// | open   | a pull request           | pull-open   |
// | draft  | a dashed pull request    | mute        |
// | merged | a merge                  | pull-merged |
// | closed | a crossed pull request   | error       |
export function StateIcon({ state }: { state: PullState | null }) {
	const drawn = "size-3.5 shrink-0";
	if (state === "open") {
		return <GitPullRequest aria-label="Open" className={`${drawn} text-pull-open`} />;
	}
	if (state === "draft") {
		return <GitPullRequestDraft aria-label="Draft" className={`${drawn} text-mute`} />;
	}
	if (state === "merged") {
		return <GitMerge aria-label="Merged" className={`${drawn} text-pull-merged`} />;
	}
	if (state === "closed") {
		return <GitPullRequestClosed aria-label="Closed" className={`${drawn} text-error`} />;
	}
	return <GitPullRequest aria-hidden="true" className={`${drawn} text-mute`} />;
}

// A pull request as the menu shows it: its state's icon, "neuodev/xhire#75" in grey, its title,
// and at its end who opened it and when it was last updated, or "Linked" for one the issue links
// to already, which can't be picked again.
function foundOf(pull: Pull, linked: string[]): Found {
	const isLinked = linked.includes(keyOf(pull));
	return {
		key: keyOf(pull),
		id: nameOf(pull),
		label: pull.title,
		icon: <StateIcon state={pull.state} />,
		hint: isLinked ? "Linked" : bylineOf(pull),
		disabled: isLinked,
	};
}

// The search as the API takes it: its words, or none for every pull request.
function searchOf(search: string): string | null {
	if (search === "") return null;
	return search;
}

// The pull requests the issue links to as shown (an optimistic link counted), by `keyOf`, for
// the menu to mark; none while they load.
function linkedOf(shown: Shown): string[] {
	if (shown.state !== "ready") return [];
	return shown.data.lines.map(keyOf);
}

// A pull request's full name, as GitHub writes it: "neuodev/xhire#75".
export function nameOf(pull: Pick<Line, "owner" | "name" | "number">): string {
	return `${pull.owner}/${pull.name}#${pull.number}`;
}

// A link's state; none when GitHub can't see it.
function stateOf(link: Line): PullState | null {
	if (link.pull === null) return null;
	return link.pull.state;
}

// A link's title, as GitHub has it, or that GitHub can't see it: its tooltip's label.
function titleOf(link: Line): string {
	if (link.pull === null) return "Not found on GitHub";
	return link.pull.title;
}

// Under the title in its tooltip: who opened it and when it was last updated; nothing for one
// GitHub can't see.
function hintOf(link: Line): string | undefined {
	if (link.pull === null) return undefined;
	return bylineOf(link.pull);
}

// Where a link opens: the PR's page GitHub gave, or its address made from its names when GitHub
// can't see it ("https://github.com/acme/app/pull/118"), for the member to see why.
export function urlOf(link: Line): string {
	if (link.pull !== null) return link.pull.url;
	return `https://github.com/${link.owner}/${link.name}/pull/${link.number}`;
}

// Who opened a pull request and when it was last updated: "jane · Oct 30"; the date alone once
// their account is gone.
export function bylineOf(pull: Pull): string {
	const updated = shortDate(pull.updatedAt);
	if (pull.author === null) return updated;
	return `${pull.author.login} · ${updated}`;
}
