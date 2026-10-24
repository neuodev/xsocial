import type { ReactNode } from "react";

// A screen's page, centred at a readable width: 56rem (896px), wide enough that a chart or a
// list of rows uses a wide panel, narrow enough that a line of text stays easy to read. Not the
// window's `main`: the app's panel that holds it is, whose bar names the page (Linear-style), so
// a page has no heading of its own; a page about one thing (a lead) has its name as one, under
// a Geist Mono eyebrow when given.
export function Page({
	eyebrow,
	title,
	children,
}: {
	eyebrow?: string;
	title?: string;
	children: ReactNode;
}) {
	return (
		<div className="mx-auto flex w-full max-w-4xl flex-col gap-4 px-6 py-8">
			<Heading eyebrow={eyebrow} title={title} />
			{children}
		</div>
	);
}

// The page's heading, with the line over it; nothing for a page without one.
function Heading({ eyebrow, title }: { eyebrow: string | undefined; title: string | undefined }) {
	if (title === undefined) return null;
	return (
		<div className="mb-4">
			<Eyebrow eyebrow={eyebrow} />
			<h1 className="text-heading-lg text-ink">{title}</h1>
		</div>
	);
}

// The line over the heading; nothing for a heading without one.
function Eyebrow({ eyebrow }: { eyebrow: string | undefined }) {
	if (eyebrow === undefined) return null;
	return <p className="mb-2 font-mono text-eyebrow text-mute uppercase">{eyebrow}</p>;
}
