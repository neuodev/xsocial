import type { ReactNode } from "react";

// A screen's page: a tight heading, under a Geist Mono eyebrow when given, over its content,
// centred at a readable width: 56rem (896px), wide enough that a chart or a list of rows uses a
// wide panel, narrow enough that a line of text stays easy to read. Not the window's `main`: the
// app's panel that holds it is.
export function Page({
	eyebrow,
	title,
	children,
}: {
	eyebrow?: string;
	title: string;
	children: ReactNode;
}) {
	return (
		<div className="mx-auto w-full max-w-4xl px-6 py-10">
			<Eyebrow eyebrow={eyebrow} />
			<h1 className="text-heading-lg text-ink">{title}</h1>
			<div className="mt-8 flex flex-col gap-4">{children}</div>
		</div>
	);
}

// The line over the heading; nothing for a screen without one.
function Eyebrow({ eyebrow }: { eyebrow: string | undefined }) {
	if (eyebrow === undefined) return null;
	return <p className="mb-2 font-mono text-eyebrow text-mute uppercase">{eyebrow}</p>;
}
