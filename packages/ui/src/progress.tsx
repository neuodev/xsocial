import { cx } from "class-variance-authority";

/**
 * How much of a task is done, a share from 0 to 1 (0.64 is 64%); null while it can't be measured,
 * a server's own step with no bytes to count ("Saving to your library…").
 */
export type Share = number | null;

/** The percent a progress shows at most. */
const FULL_PERCENT = 100;

/**
 * A share as the whole percent it shows, floored so it never claims more than is done, and kept
 * within 0–100.
 *
 * | share | percent |
 * | ----- | ------- |
 * | 0.643 | 64      |
 * | 0.999 | 99      |
 * | 1.2   | 100     |
 * | −0.1  | 0       |
 * | NaN   | 0       |
 */
export function percentOf(share: number): number {
	if (Number.isNaN(share)) return 0;
	return Math.floor(Math.min(Math.max(share, 0), 1) * FULL_PERCENT);
}

/**
 * The percent a progress tells screen readers (`aria-valuenow`); none while it can't be measured,
 * which ARIA reads as "busy", with no number: 0.64 → 64, null → undefined.
 */
function ariaPercentOf(share: Share): number | undefined {
	if (share === null) return undefined;
	return percentOf(share);
}

/**
 * Progress along a line: DESIGN.md's 2 px track, filling with the accent as `share` grows (each
 * step eased over 150 ms, so it glides rather than jumps); while the share can't be measured, a
 * soft band of the accent sweeps along it instead, never a spinner. Its caller places it: a file's
 * row lays it along its bottom edge. Read to screen readers as `label` and, when measured, its
 * percent.
 *
 *   ━━━━━━━━━━━━━━━━──────────   0.64
 *   ───────━━━━━───────────────   null, sweeping
 */
export function ProgressBar({
	share,
	label,
	className,
}: {
	share: Share;
	/** What is in progress, for screen readers: "Uploading launch.mp4". */
	label: string;
	/** Where the caller puts it: "absolute inset-x-0 bottom-0". */
	className?: string;
}) {
	return (
		<div
			role="progressbar"
			aria-label={label}
			aria-valuemin={0}
			aria-valuemax={FULL_PERCENT}
			aria-valuenow={ariaPercentOf(share)}
			className={cx("h-0.5 w-full overflow-hidden bg-track", className)}
		>
			<BarFill share={share} />
		</div>
	);
}

/** The bar's fill: as wide as the share done, rounded at its leading end; a sweep when unmeasured. */
function BarFill({ share }: { share: Share }) {
	if (share === null) return <span className="block size-full progress-sweep" />;
	return (
		<span
			className="block h-full rounded-e-full bg-accent transition-[width] duration-150 ease-linear motion-reduce:transition-none"
			style={{ width: `${percentOf(share)}%` }}
		/>
	);
}
