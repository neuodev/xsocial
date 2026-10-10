import type { ReactNode } from "react";

// A settings section: a hairline card with a label and a line of help under it.
export function Card({
	title,
	help,
	children,
}: {
	title: string;
	help: string;
	children: ReactNode;
}) {
	return (
		<section className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-5">
			<div>
				<h2 className="text-label-sm text-ink">{title}</h2>
				<p className="mt-1 text-body-sm text-mute">{help}</p>
			</div>
			{children}
		</section>
	);
}
