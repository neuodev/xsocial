import type { ReactNode } from "react";

// A hairline card telling the user what to do next, e.g. that the Apify token is missing.
// `tone` "warning" uses DESIGN.md's warning wash for something blocking the monitor.
export function Notice({
	tone,
	title,
	children,
}: {
	tone: "info" | "warning";
	title: string;
	children: ReactNode;
}) {
	const colors = {
		info: "border-hairline bg-canvas-elevated",
		warning: "border-warning bg-warning-soft",
	};
	return (
		<div className={`rounded-md border p-4 ${colors[tone]}`}>
			<p className="text-label-sm text-ink">{title}</p>
			<div className="mt-1 text-body-md text-body">{children}</div>
		</div>
	);
}
