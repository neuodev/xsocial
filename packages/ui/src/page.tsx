import type { ReactNode } from "react";

// A screen's frame: a Geist Mono eyebrow and a tight heading over its content, centred at a
// readable width.
export function Page({
	eyebrow,
	title,
	children,
}: {
	eyebrow: string;
	title: string;
	children: ReactNode;
}) {
	return (
		<main className="mx-auto w-full max-w-3xl px-6 py-10">
			<p className="font-mono text-eyebrow text-mute uppercase">{eyebrow}</p>
			<h1 className="mt-2 text-heading-lg text-ink">{title}</h1>
			<div className="mt-8 flex flex-col gap-4">{children}</div>
		</main>
	);
}
