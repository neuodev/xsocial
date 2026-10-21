import { cva, type VariantProps } from "class-variance-authority";
import type { ReactNode } from "react";

// The card, by tone: "info" a plain hairline card; "warning" DESIGN.md's warning wash, for
// something blocking the monitor.
const notice = cva("rounded-md border p-4", {
	variants: {
		tone: {
			info: "border-hairline bg-canvas-elevated",
			warning: "border-warning bg-warning-soft",
		},
	},
});

// A hairline card telling the user what to do next, e.g. that the Apify token is missing.
export function Notice({
	tone,
	title,
	children,
}: {
	tone: NonNullable<VariantProps<typeof notice>["tone"]>;
	title: string;
	children: ReactNode;
}) {
	return (
		<div className={notice({ tone })}>
			<p className="text-label-sm text-ink">{title}</p>
			<div className="mt-1 text-body-md text-body">{children}</div>
		</div>
	);
}
