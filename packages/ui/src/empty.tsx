import type { ReactNode } from "react";

// What a screen with nothing in it yet shows, as Linear shows one: a small block in the middle
// of the panel, its art (about 80 × 70), a title, a sentence or two on what goes here and how,
// and the screen's action to start, all left-aligned in a narrow column.
//
//   ┌──────────────────────────────────────────────┐
//   │                                              │
//   │               ┌──┐                           │
//   │               │▤ │╮      ← `art`             │
//   │               └──┘                           │
//   │               No drafts yet                  │
//   │               Write a post for your…         │
//   │               (+ New draft)                  │
//   │                                              │
//   └──────────────────────────────────────────────┘
export function EmptyState({
	art,
	title,
	text,
	action,
}: {
	art: ReactNode;
	title: string;
	text: string;
	action?: ReactNode;
}) {
	// As tall as the panel: its whole height when it is the screen itself (`min-h-full`), the rest
	// of a column it is put in under a bar or tabs (`flex-1`).
	return (
		<div className="flex min-h-full flex-1 items-center justify-center p-8">
			<div className="flex w-full max-w-sm flex-col items-start">
				<div className="mb-4">{art}</div>
				<h2 className="text-label-sm text-ink">{title}</h2>
				<p className="mt-1.5 text-body-sm text-mute">{text}</p>
				<Action action={action} />
			</div>
		</div>
	);
}

function Action({ action }: { action: ReactNode }) {
	if (action === undefined || action === null) return null;
	return <div className="mt-4">{action}</div>;
}
