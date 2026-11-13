import { Checkbox, MarkdownLine, Segmented } from "@xsocial/ui";
import { ChevronRight, MessageSquare } from "lucide-react";

import { api, type ChangedFile, toastFailure } from "@/api";
import { folderOf } from "@/components/pulls/folders";
import { LinesChanged } from "@/components/pulls/lines";
import { baseName } from "@/components/pulls/order";
import { plural } from "@/format";

// A changed file's header in the code, as Zed's diff shows one: the fold's caret, its name, then
// its folder dimmed, where it was renamed from, its lines added and removed, and its "Viewed"
// box; for a picture (an SVG), a switch between it drawn and its patch, "Raw | Rendered"; why it
// changed under it (`why`, left out when pinned); how many open threads its lines have (`threads`,
// threads.ts), so one folded (viewed) still says it is talked about. The page's virtual list draws
// it as the first row of the file's card, its lines the rows after (list.tsx), and pins it over
// them while they scroll past. A press folds or unfolds the file; ticking "Viewed" folds it
// (unticking opens it), as GitHub does.
//
//   ▾ 0047_diffs.sql api/migrations/                    💬 2   +40 −0   ☐ Viewed
//     Adds the diffs table, one row per build of a PR's files.
//   ▾ access.svg web/…/rtl/                  [Raw|Rendered]   +1 −0    ☐ Viewed
export function FileHeader({
	file,
	why,
	viewed,
	onViewed,
	open,
	onFold,
	rendered,
	onRender,
	threads,
}: {
	file: ChangedFile;
	// How many open threads its lines have.
	threads: number;
	// Why it changed, once ordered; none before, or when pinned over its lines.
	why: string | null;
	// Whether the member marked it viewed, and marking it, or not; no box before the pull request
	// is prepared for review (null), as viewed marks are a diff's.
	viewed: boolean;
	onViewed: ((viewed: boolean) => void) | null;
	// Whether it shows its lines, and folding or unfolding it: the page keeps it, so a file
	// scrolled away and back (the list mounts only what is near the screen) stays as it was.
	open: boolean;
	onFold: (open: boolean) => void;
	// Whether a picture shows drawn (null for a file that can't), and switching it.
	rendered: boolean | null;
	onRender: (rendered: boolean) => void;
}) {
	return (
		<div className="flex flex-col">
			<div className="flex items-center gap-3 pe-3">
				<button
					type="button"
					aria-expanded={open}
					onClick={() => onFold(!open)}
					className="flex min-w-0 flex-1 items-center gap-2 py-2 ps-3 text-start"
				>
					<ChevronRight
						aria-hidden="true"
						data-open={open}
						className="size-4 shrink-0 text-fg-tertiary transition-transform duration-150 data-[open=true]:rotate-90"
					/>
					<span className="shrink-0 font-medium text-fg-primary text-ui">
						{baseName(file.path)}
					</span>
					<span className="min-w-0 truncate text-fg-tertiary text-ui">{folderOf(file.path)}</span>
					<Renamed previous={file.previous} />
				</button>
				<Rendering path={file.path} rendered={rendered} onRender={onRender} />
				<ThreadCount count={threads} />
				<span className="shrink-0 text-meta">
					<LinesChanged additions={file.additions} deletions={file.deletions} />
				</span>
				<Viewed path={file.path} viewed={viewed} onViewed={onViewed} onFold={onFold} />
			</div>
			<Why why={why} />
		</div>
	);
}

// The file's "Viewed" box: ticking it folds the file, unticking opens it; nothing before the
// pull request is prepared for review.
function Viewed({
	path,
	viewed,
	onViewed,
	onFold,
}: {
	path: string;
	viewed: boolean;
	onViewed: ((viewed: boolean) => void) | null;
	onFold: (open: boolean) => void;
}) {
	if (onViewed === null) return null;
	return (
		<span className="flex shrink-0 items-center gap-1.5 text-fg-tertiary text-meta">
			<Checkbox
				checked={viewed}
				label={`${baseName(path)} viewed`}
				onChange={(next) => {
					onFold(!next);
					onViewed(next);
				}}
			/>
			<span aria-hidden="true">Viewed</span>
		</span>
	);
}

// How a picture shows, its patch ("Raw") or drawn ("Rendered"), and switching it; nothing for
// a file that can't be drawn.
const SHOWN = [
	{ value: "raw", label: "Raw" },
	{ value: "rendered", label: "Rendered" },
] as const;

function Rendering({
	path,
	rendered,
	onRender,
}: {
	path: string;
	rendered: boolean | null;
	onRender: (rendered: boolean) => void;
}) {
	if (rendered === null) return null;
	return (
		<Segmented
			label={`How ${baseName(path)} shows`}
			options={SHOWN}
			value={rendered ? "rendered" : "raw"}
			onChange={(value) => onRender(value === "rendered")}
		/>
	);
}

// How many open threads a file's lines have, a speech mark and the count, quiet as its other
// facts, in its header and its row of the tree (tree.tsx); nothing for none.
export function ThreadCount({ count }: { count: number }) {
	if (count === 0) return null;
	return (
		<span className="flex shrink-0 items-center gap-1 text-fg-tertiary text-meta tabular-nums">
			<MessageSquare aria-hidden="true" className="size-3.5" />
			<span className="sr-only">{plural(count, "open thread", "open threads")}</span>
			<span aria-hidden="true">{count}</span>
		</span>
	);
}

// Where the file was renamed from, after its folder: "from api/src/old.rs"; nothing otherwise.
function Renamed({ previous }: { previous: string | null }) {
	if (previous === null) return null;
	return <span className="min-w-0 truncate text-fg-tertiary text-meta">from {previous}</span>;
}

// Why it changed, under its header, in line with its name, its Markdown shown (a name in
// backticks as code); nothing before it is ordered, nor when pinned.
function Why({ why }: { why: string | null }) {
	if (why === null) return null;
	return (
		<p className="px-3 pb-2 ps-9 text-fg-secondary text-ui">
			<MarkdownLine text={why} openLink={(url) => toastFailure(api.openLink(url))} />
		</p>
	);
}
