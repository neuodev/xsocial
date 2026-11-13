import type { RepositoryId } from "@xsocial/common";
import { Button, Dialog, IconButton, Menu, Notice, Skeleton, Spinner } from "@xsocial/ui";
import { ExternalLink, ListOrdered } from "lucide-react";
import { startTransition, useMemo, useOptimistic, useState } from "react";

import { api, type Diff, type Diffs, type Progress, type Pull, toastFailure } from "@/api";
import { ALL_BUT_EVERYTHING } from "@/changes";
import { BarActions } from "@/components/frame";
import type { Line } from "@/components/issues/linked";
import { nameOf as memberName, memberOf, type Team } from "@/components/issues/people";
import { bylineOf, nameOf, StateIcon, urlOf } from "@/components/issues/pulls";
import { type Annotating, useAnnotating } from "@/components/pulls/annotating";
import { LinesChanged } from "@/components/pulls/lines";
import { FileList, type FileListing, useFileList } from "@/components/pulls/list";
import { type Laid, laidOut, unordered } from "@/components/pulls/order";
import { progressLine, useProgress } from "@/components/pulls/progress";
import { pendingDiff, standingOf, stopQuestion, underWay } from "@/components/pulls/standing";
import type { Commits } from "@/components/pulls/svg";
import { FileTree } from "@/components/pulls/tree";
import { builtOf, pickedOf, versionName } from "@/components/pulls/versions";
import { type Marking, marked } from "@/components/pulls/viewed";
import { plural } from "@/format";
import { cacheOf, type Loaded, useCommand } from "@/hooks/command";
import { useDetail } from "@/hooks/frame";
import { useNow } from "@/hooks/now";

// A pull request's own page (docs/pulls.md, §6.3), in its issue's place, laid out as Zed's diff
// in DESIGN.md's Linear design: on the left, its changed files as a tree under each layer
// (tree.tsx); on the right, the whole width given to the code: what it is (its title, branches,
// who opened it, its size), then its files in the order to read them, layer by layer, each its
// header (staying on top as its code scrolls), why it changed, and its patch, coloured; the tests
// folded last. Its full name ends the panel's path; Esc goes back to the issue (issues/page.tsx).
// Where its preparing stands is in the bar (`Standing`): how far Claude is, with a spinner.
// Opened again, it shows what it last loaded at once, a spinner in the bar while it loads anew.
// Prepared more than once (a push, then again), the bar's picker (`Versions`) shows an order
// prepared before, at its commit, beside the latest.
//
// Before it is prepared for review, it shows as any diff viewer would: its files as GitHub lists
// them now, in GitHub's order under one heading, "Changed files", with their patches and
// pictures, without viewed boxes (marks are a diff's). Its primary action, "Prepare for review",
// is where Linear puts a page's: last at the bar's right end, after ↗, as Work's "New issue";
// preparing it swaps in its diff's files, in the order to read them.
//
//   Work › #42 › neuodev/xhire#75   ◌ Ordering the files · read 23 of 57  ↗  (⇅ Prepare for review)
//   ┌ Schema · 1 file ─────────┬─────────────────────────────────────────────────────────────┐
//   │  ▢ api/migrations        │ Link issues to their pull requests                          │
//   │     ⊞ 0047_diffs.sql +40 │ ⎇ feat/pulls → main · jane · Oct 30 · +412 −37 · 14 files   │
//   │ UI · 1 file              │                                                             │
//   │  ▢ desktop/src           │ Schema · 1 file                                             │
//   │     ⊡ page.tsx    +12 −3 │ ▾ 0047_diffs.sql api/migrations/                    +40 −0  │
//   │ Tests · 3 files          │   Adds the diffs table, one row per build.                  │
//   │  …                       │   @@ -0,0 +1,40 @@ …                                         │
//   └──────────────────────────┴─────────────────────────────────────────────────────────────┘
//
// Starting is optimistic (AGENTS.md, React): it waits for the member's desktop at once, then
// holds until the diffs load again. Starting over a diff under way stops someone's build, so it
// asks first.
export function PullPage({
	issueId,
	line,
	team,
	onBack,
}: {
	issueId: string;
	line: Line;
	team: Team;
	onBack: () => void;
}) {
	useDetail(nameOf(line), onBack);
	const [links] = useCommand(() => api.issuePulls(issueId), issueId);
	const pull = livePull(links, line);
	const asked = { repositoryId: line.repositoryId, number: line.number };
	// Each load shown from its last answer at once, opened again, while it loads anew behind it
	// (`refreshing`, a spinner in the bar).
	const [diffs, reload, refreshingDiffs] = useCommand(() => api.pullDiffs(asked), nameOf(line), {
		cache: DIFFS,
	});
	const [latest, show] = useOptimistic(latestOf(diffs), shownPending);
	// The order shown: one prepared before, as the member chose it in the bar (`Versions`), for
	// this pull request, while it is still built; else the latest diff's.
	const [picked, setPicked] = useState<{ pull: string; id: string } | null>(null);
	const chosen = pickedOf(diffsOf(diffs), picked?.pull === nameOf(line) ? picked.id : null);
	const kept = chosen ?? keptOf(latest);
	// The diff's files once it has some, else the pull request's as GitHub lists them now; nothing
	// asked before its diffs answer, so GitHub isn't read for a PR that has a diff (3 s, wasted).
	// Read again only as the diff changes, or on a sign-in (each read of a PR's asks GitHub, page
	// by page; its files at a commit never change).
	const waiting = latest.state === "loading";
	const [shown, , refreshingShown] = useCommand(
		() => shownOf({ waiting, diff: kept, pull: asked }),
		`${nameOf(line)}\n${sourceOf({ waiting, diff: kept })}`,
		{ unshown: ALL_BUT_EVERYTHING, cache: SHOWN },
	);
	// Laid out once per load, so its rows keep their identity as the list scrolls.
	const laid = useMemo(() => laidOf(shown), [shown]);
	const [views, reloadViews, refreshingViews] = useCommand(
		() => viewsOf(kept),
		kept?.id ?? "none",
		{ cache: VIEWS },
	);
	const refreshing = refreshingDiffs || refreshingShown || refreshingViews;
	// How far this desktop's build of the latest diff is, as Claude works on it, whichever is shown.
	const progress = useProgress(latestDiff(latest)?.id ?? null);
	const [viewedPaths, showMarked] = useOptimistic(viewedOf(views), marked);
	// One set per change of the viewed files, so the list's rows aren't laid out again each render.
	const viewed = useMemo(() => new Set(viewedPaths), [viewedPaths]);
	// The lines the org's members highlighted, commented on and replied to (annotating.ts).
	const annotating = useAnnotating({ pull: asked, key: nameOf(line), team });
	// The code pane, which scrolls the files' virtual list (list.tsx), once mounted.
	const [pane, setPane] = useState<HTMLDivElement | null>(null);
	const listing = useFileList({
		commits: commitsOf(shown),
		laid: readyOf(laid),
		viewed,
		pane,
		annotations: annotating.annotations,
	});

	// Shows the diff waiting for the member's desktop at once, starts it, then holds it until
	// the diffs load again.
	function start(headSha: string) {
		startTransition(async () => {
			const me = team.me;
			if (me !== null) {
				show(pendingDiff({ ...asked, headSha, me, now: Date.now() }));
			}
			await toastFailure(api.startDiff(asked));
			await reload();
		});
	}

	// "Prepare for review" at the pull request's head now: asked first while a build is under
	// way (it stops someone's), else started at once.
	const [asking, setAsking] = useState(false);
	function prepare() {
		if (pull === null) return;
		if (underWay(latestDiff(latest))) return setAsking(true);
		start(pull.headSha);
	}

	// Ticks or unticks the files at once, marks them, then holds them until the views load again;
	// none before it is prepared (no viewed boxes then: marks are a diff's).
	const mark = markingOf(kept, (id, marking) => {
		startTransition(async () => {
			showMarked(marking);
			await toastFailure(api.markDiffViews({ id, ...marking }));
			await reloadViews();
		});
	});

	return (
		<>
			<div className="flex h-full">
				<Tree
					laid={laid}
					viewed={viewed}
					onMark={mark}
					onJump={listing.jump}
					threadsOf={listing.threadsOf}
				/>
				<div ref={setPane} className="relative min-w-0 flex-1 overflow-y-auto">
					<article className="flex flex-col gap-6 px-6 pt-6 pb-16">
						<Header line={line} pull={pull} />
						<Outdated diff={chosen ?? latestDiff(latest)} pull={pull} />
						<NoLayers diff={kept} />
						<Files
							laid={laid}
							listing={listing}
							viewed={viewed}
							onMark={mark}
							annotating={annotating}
						/>
					</article>
				</div>
			</div>
			<StartOver
				question={questionOf(latestDiff(latest), team)}
				open={asking}
				onClose={() => setAsking(false)}
				onConfirm={() => {
					setAsking(false);
					if (pull !== null) start(pull.headSha);
				}}
			/>
			<BarActions>
				<Standing latest={latest} team={team} progress={progress} refreshing={refreshing} />
				<Versions
					diffs={diffsOf(diffs)}
					shown={kept}
					onPick={(id) => setPicked({ pull: nameOf(line), id })}
				/>
				<IconButton
					label="Open on GitHub"
					icon={<ExternalLink aria-hidden="true" className="size-4" />}
					onClick={() => toastFailure(api.openLink(urlOf(line)))}
				/>
				<PrepareButton pull={pull} onPrepare={prepare} />
			</BarActions>
		</>
	);
}

// The page's loads as last answered, by PR (and source), for a page opened again to show them
// at once while they load anew: its diffs, the files shown, and those viewed.
const DIFFS = cacheOf<Diffs>();
const SHOWN = cacheOf<Shown | null>();
const VIEWS = cacheOf<string[]>();

// The latest diff as loaded: null before any.
type Latest = Loaded<Diff | null>;

// The latest diff with one just started shown in its place, before the app answers.
function shownPending(_: Latest, pending: Diff): Latest {
	return { state: "ready", data: pending };
}

// The pull request's latest diff, the first of its diffs (newest first), once they load.
function latestOf(diffs: Loaded<Diffs>): Latest {
	if (diffs.state !== "ready") return diffs;
	return { state: "ready", data: diffs.data.diffs.at(0) ?? null };
}

// The latest diff whose files the API keeps: none before any, nor for the one just started
// (the app hasn't answered with it yet), nor for one superseded (its files went).
function keptOf(latest: Latest): Diff | null {
	if (latest.state !== "ready" || latest.data === null) return null;
	if (latest.data.id === "pending" || latest.data.status === "superseded") return null;
	return latest.data;
}

// What the code shows: the files laid out, and the commits they were listed at (their pictures
// are read at).
type Shown = { laid: Laid; commits: Commits };

// Where the code's files come from, as the loader's key: nothing yet while the diffs load
// ("waiting"), the kept diff (its id), or the pull request itself ("pull").
function sourceOf({ waiting, diff }: { waiting: boolean; diff: Diff | null }): string {
	if (waiting) return "waiting";
	if (diff !== null) return diff.id;
	return "pull";
}

// The kept diff's files, as GitHub listed them when it started, in its order once built; without
// one, the pull request's as GitHub lists them now, in GitHub's order; none while the diffs load.
async function shownOf({
	waiting,
	diff,
	pull,
}: {
	waiting: boolean;
	diff: Diff | null;
	pull: { repositoryId: RepositoryId; number: number };
}): Promise<Shown | null> {
	if (waiting) return null;
	if (diff !== null) {
		const snapshot = await api.diffFiles(diff.id);
		const commits = { repositoryId: diff.repositoryId, head: diff.headSha, base: diff.baseSha };
		return { laid: laidOut(diff, snapshot), commits };
	}
	const files = await api.pullFiles(pull);
	const commits = { repositoryId: pull.repositoryId, head: files.headSha, base: files.baseSha };
	return { laid: unordered(files.files), commits };
}

// The files laid out, once loaded; loading still while the diffs load.
function laidOf(shown: Loaded<Shown | null>): Loaded<Laid | null> {
	if (shown.state !== "ready") return shown;
	if (shown.data === null) return { state: "loading" };
	return { state: "ready", data: shown.data.laid };
}

// The commits the files were listed at, once loaded; none before.
function commitsOf(shown: Loaded<Shown | null>): Commits | null {
	if (shown.state !== "ready" || shown.data === null) return null;
	return shown.data.commits;
}

// How the files are marked viewed, by `mark` with the kept diff's id; none without a diff.
function markingOf(
	diff: Diff | null,
	mark: (id: string, marking: Marking) => void,
): ((marking: Marking) => void) | null {
	if (diff === null) return null;
	return (marking) => mark(diff.id, marking);
}

// The pull request as GitHub has it now: from the issue's links as they load again, else as it
// was when opened; null when GitHub can't see it.
function livePull(links: Loaded<{ pulls: Line[] }>, line: Line): Pull | null {
	if (links.state !== "ready") return line.pull;
	const found = links.data.pulls.find(
		(link) => link.repositoryId === line.repositoryId && link.number === line.number,
	);
	if (found === undefined) return line.pull;
	return found.pull;
}

// The kept diff's files the member marked viewed; none without one.
async function viewsOf(diff: Diff | null): Promise<string[]> {
	if (diff === null) return [];
	return (await api.diffViews(diff.id)).paths;
}

// The viewed files as loaded; none while they load or couldn't be (the toast says why).
function viewedOf(views: Loaded<string[]>): string[] {
	if (views.state !== "ready") return [];
	return views.data;
}

// What the files' viewed boxes need: the files viewed, and how to mark some (none before the
// pull request is prepared for review: no boxes).
type Viewing = { viewed: Set<string>; onMark: ((marking: Marking) => void) | null };

// The files laid out, once loaded; none before, nor without a diff.
function readyOf(laid: Loaded<Laid | null>): Laid | null {
	if (laid.state !== "ready") return null;
	return laid.data;
}

// The files down the side, once laid out, a press scrolling the list to one; nothing before.
function Tree({
	laid,
	onJump,
	threadsOf,
	...viewing
}: {
	laid: Loaded<Laid | null>;
	onJump: (path: string) => void;
	threadsOf: (path: string) => number;
} & Viewing) {
	if (laid.state !== "ready" || laid.data === null) return null;
	return <FileTree laid={laid.data} onJump={onJump} threadsOf={threadsOf} {...viewing} />;
}

// Its title, then its branches, who opened it and when it was updated, and its size; its full
// name alone when GitHub can't see it.
function Header({ line, pull }: { line: Line; pull: Pull | null }) {
	if (pull === null) {
		return (
			<h1 className="text-fg-primary text-heading-md">{nameOf(line)} · Not found on GitHub</h1>
		);
	}
	return (
		<header className="flex flex-col gap-2">
			<h1 dir="auto" className="text-fg-primary text-heading-md">
				{pull.title}
			</h1>
			<p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-fg-tertiary text-meta">
				<StateIcon state={pull.state} />
				<span className="font-mono">
					{pull.headRef} → {pull.baseRef}
				</span>
				<span>· {bylineOf(pull)} ·</span>
				<LinesChanged additions={pull.additions} deletions={pull.deletions} />
				<span className="tabular-nums">· {plural(pull.changedFiles, "file", "files")}</span>
			</p>
		</header>
	);
}

// The latest diff, once loaded: null before any, or while it loads.
function latestDiff(latest: Latest): Diff | null {
	if (latest.state !== "ready") return null;
	return latest.data;
}

// Where its preparing stands, in the bar before its actions, as Linear shows a page's work under
// way: while it is prepared, a spinner and how far Claude is, when this desktop prepares it
// ("Ordering the files · read 23 of 57"), else who prepares it ("Waiting for jane's desktop");
// once prepared, quietly when ("Prepared by your desktop · 2 hr. ago"); why it couldn't be, in
// red. A spinner alone while the page loads anew behind what it showed (`refreshing`); nothing
// before it was ever prepared (its primary action says it).
//
//   ◌ Ordering the files · read 23 of 57     ↗  (⇅ Prepare for review)
function Standing({
	latest,
	team,
	progress,
	refreshing,
}: {
	latest: Latest;
	team: Team;
	progress: Progress | null;
	refreshing: boolean;
}) {
	const now = useNow(30_000);
	const diff = latestDiff(latest);
	if (diff === null || diff.status === "superseded") return <Refreshing refreshing={refreshing} />;
	const standing = standingOf({
		diff,
		headSha: "",
		now,
		me: team.me,
		nameOf: (id) => nameFor(team, id),
	});
	if (underWay(diff)) {
		const line = progress === null ? standing.line : progressLine(progress);
		return (
			<span className="flex min-w-0 items-center gap-2 text-fg-secondary text-meta">
				<Spinner label="Preparing it for review" />
				<span className="truncate">{line}</span>
			</span>
		);
	}
	const tone = diff.status === "failed" ? "text-danger" : "text-fg-tertiary";
	return (
		<span className={`flex min-w-0 items-center gap-2 text-meta ${tone}`}>
			<Refreshing refreshing={refreshing} />
			<span className="truncate">{standing.line}</span>
		</span>
	);
}

// The spinner of a page loading anew behind what it showed; nothing otherwise.
function Refreshing({ refreshing }: { refreshing: boolean }) {
	if (!refreshing) return null;
	return <Spinner label="Checking for a newer version" />;
}

// The pull request's diffs as loaded, newest first; none while they load.
const NO_DIFFS: Diff[] = [];
function diffsOf(diffs: Loaded<Diffs>): Diff[] {
	if (diffs.state !== "ready") return NO_DIFFS;
	return diffs.data.diffs;
}

// The orders prepared before, in the bar before where its preparing stands: a pill naming the
// one shown by its commit ("9f3c1d2 · 1 hr. ago · latest"), opening the list of every built one
// (versions.ts), so the order at the commit before a push reads beside the one after. "Earlier
// orders" while the one shown isn't built (prepared again, under way); nothing with one or none.
//
//   (1d5fe91 · 2 days ago ▾)  ◌ Ordering the files · read 23 of 57  ↗  (⇅ Prepare for review)
function Versions({
	diffs,
	shown,
	onPick,
}: {
	diffs: readonly Diff[];
	shown: Diff | null;
	onPick: (id: string) => void;
}) {
	const now = useNow(60_000);
	const built = builtOf(diffs);
	if (built.length < 2) return null;
	const options = built.map((diff, at) => ({
		value: diff.id,
		label: versionName(diff, { latest: at === 0, now }),
	}));
	return (
		<Menu
			aria-label="The order shown"
			value={shownId(shown, built)}
			options={options}
			onChange={onPick}
			placeholder="Earlier orders"
		/>
	);
}

// The id of the order shown among the built ones, for the picker to check it; none when the one
// shown isn't among them (the latest, under way).
function shownId(shown: Diff | null, built: readonly Diff[]): string {
	if (shown === null || !built.some((diff) => diff.id === shown.id)) return "";
	return shown.id;
}

// That the order shown (`diff`: the one chosen, else the latest) read an older head than the pull
// request's now; nothing while it is current, nor before it was prepared, nor while a member's
// starting over hasn't loaded yet (superseded).
function Outdated({ diff, pull }: { diff: Diff | null; pull: Pull | null }) {
	if (diff === null || pull === null || diff.status === "superseded") return null;
	if (diff.headSha === pull.headSha) return null;
	return (
		<Notice tone="info" title="The pull request has new commits since">
			Its order may miss what they changed: prepare it for review again.
		</Notice>
	);
}

// "Prepare for review", the page's primary action at the bar's right end, ordering the files at
// the pull request's head now (again, once prepared); disabled while GitHub can't see it.
function PrepareButton({ pull, onPrepare }: { pull: Pull | null; onPrepare: () => void }) {
	return (
		<Button
			variant="primary"
			icon={<ListOrdered aria-hidden="true" className="size-4" />}
			disabled={pull === null}
			onClick={onPrepare}
		>
			Prepare for review
		</Button>
	);
}

// That the diff copied no layers, so every file went to Other: the repository had none set
// when it started. Nothing while it has some, or isn't ordered yet.
function NoLayers({ diff }: { diff: Diff | null }) {
	if (diff === null || diff.status !== "built" || diff.layers.length > 0) return null;
	return (
		<Notice tone="info" title="This repository had no layers">
			So every file is in Other. Set its layers in Settings › GitHub, then prepare it for review
			again.
		</Notice>
	);
}

// Asks before starting over a diff under way: its build stops, and the member's starts.
function StartOver({
	question,
	open,
	onClose,
	onConfirm,
}: {
	question: string;
	open: boolean;
	onClose: () => void;
	onConfirm: () => void;
}) {
	return (
		<Dialog
			open={open}
			onOpenChange={(next) => {
				if (!next) onClose();
			}}
			title={question}
			description="Its desktop stops ordering the files, and yours orders them again at the pull request's head."
			size="small"
		>
			<div className="flex justify-end gap-2">
				<Button variant="ghost" onClick={onClose}>
					Cancel
				</Button>
				<Button variant="primary" onClick={onConfirm}>
					Start over
				</Button>
			</div>
		</Dialog>
	);
}

// The question asked before starting over, for a diff under way; none otherwise.
function questionOf(diff: Diff | null, team: Team): string {
	if (diff === null) return "Start over?";
	return stopQuestion(diff, team.me, (id) => nameFor(team, id));
}

// A member's name by their id, as issues name them: "Jane Doe"; "a former member" once they left.
function nameFor(team: Team, id: string): string {
	const member = memberOf(team.members, id);
	if (member === null) return "a former member";
	return memberName(member);
}

// The changed files: cards in their shape while they load; nothing before a diff; then the
// virtual list of them (list.tsx), each layer's files under its heading, the tests folded last.
function Files({
	laid,
	listing,
	annotating,
	...viewing
}: { laid: Loaded<Laid | null>; listing: FileListing; annotating: Annotating } & Viewing) {
	if (laid.state === "loading") return <FilesSkeleton />;
	if (laid.state === "failed" || laid.data === null) return null;
	return <FileList listing={listing} annotating={annotating} {...viewing} />;
}

// Two cards in the shape of the files', while they load.
function FilesSkeleton() {
	return (
		<div className="flex flex-col gap-3">
			<Skeleton className="h-5 w-40" label="Loading its changed files" />
			<Skeleton className="h-32 w-full" />
			<Skeleton className="h-32 w-full" />
		</div>
	);
}
