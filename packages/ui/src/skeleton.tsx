import { cx } from "class-variance-authority";

// A placeholder in the shape of content on its way: a pulsing hairline-grey block, sized by the
// caller to match what will replace it. Loading is always shown this way, never as a spinner;
// `label` is read to screen readers only.
export function Skeleton({ className, label }: { className: string; label?: string }) {
	return (
		<div className={cx("animate-pulse rounded-sm bg-hairline-soft", className)}>
			<span className="sr-only">{label ?? "Loading"}</span>
		</div>
	);
}
