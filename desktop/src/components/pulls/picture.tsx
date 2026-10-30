import { Skeleton } from "@xsocial/ui";

import type { ChangedFile, Side } from "@/api";
import { useFile } from "@/components/pulls/contents";
import { type Commits, sideName, sidesOf, sourceOf, whereOn } from "@/components/pulls/svg";

// An SVG of a pull request drawn as the picture it is, as GitHub's rich diff and Zed's image
// viewer show one: before the change (at the base) and after it (at the head), side by side, each
// on a checkerboard, fetched as it comes on screen (contents.ts); an added file after alone, a
// removed one before alone. Its card's last row in the virtual list (list.tsx), under its header:
// always PICTURE_HEIGHT tall, whatever the picture's size, so the list knows its height before it
// is drawn.
//
//   ┌ ▾ access.svg web/…/rtl/                   [Raw|Rendered] +1 −0 ☐ Viewed ┐
//   │ Before                               After                              │
//   │ ┌──────────────────────────────┐  ┌──────────────────────────────┐      │
//   │ │░░░░░░░░░░░ (picture) ░░░░░░░░│  │░░░░░░░░░░░ (picture) ░░░░░░░░│      │
//   │ └──────────────────────────────┘  └──────────────────────────────┘      │
//   └─────────────────────────────────────────────────────────────────────────┘

// The row's height in pixels: 12 + the side's name 20 + 8 + the frame 224 + 12, and its 1px
// edge top and bottom.
export const PICTURE_HEIGHT = 12 + 20 + 8 + 224 + 12 + 2;

export function Picture({ commits, file }: { commits: Commits; file: ChangedFile }) {
	return (
		<div
			className="grid auto-cols-fr grid-flow-col gap-3 rounded-b-card border border-code-edge bg-raised p-3"
			style={{ height: PICTURE_HEIGHT }}
		>
			{sidesOf(file).map((side) => (
				<Drawn key={side} commits={commits} file={file} side={side} />
			))}
		</div>
	);
}

type Drawing = { commits: Commits; file: ChangedFile; side: Side };

// One side: its name, then the file as it stands there, drawn in its frame.
function Drawn(drawing: Drawing) {
	return (
		<figure className="flex min-w-0 flex-col gap-2">
			<figcaption className="h-5 text-fg-tertiary text-meta">{sideName(drawing.side)}</figcaption>
			<div className="checker flex h-56 items-center justify-center overflow-hidden rounded-code border border-code-edge p-3">
				<Frame {...drawing} />
			</div>
		</figure>
	);
}

// What the frame holds where the file is on that side; that it isn't, where it isn't.
function Frame({ commits, file, side }: Drawing) {
	const where = whereOn(file, side, commits);
	if (where === null) return <Absent />;
	return <Shown asked={where} side={side} />;
}

// That the file isn't on this side's commit.
function Absent() {
	return <p className="text-fg-tertiary text-meta">Not in this commit</p>;
}

// The file fetched: a skeleton meanwhile; why it couldn't be; or its picture, filling the frame
// in its own proportions (an icon of 16px grown to be seen; one with only a viewBox, which an
// image of no size would draw 0px wide, too).
function Shown({
	asked,
	side,
}: {
	asked: { repositoryId: string; path: string; commit: string };
	side: Side;
}) {
	const fetched = useFile(asked);
	if (fetched === null) return <Skeleton className="size-full" label={`Loading ${asked.path}`} />;
	if (fetched.state === "failed") {
		return <p className="text-center text-fg-tertiary text-meta">{fetched.error}</p>;
	}
	if (fetched.text === null) return <Absent />;
	return (
		<img
			src={sourceOf(fetched.text)}
			alt={`${asked.path}, ${sideName(side).toLowerCase()}`}
			className="size-full object-contain"
		/>
	);
}
