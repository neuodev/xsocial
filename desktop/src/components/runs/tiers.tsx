import type { Tier, TierShare } from "@/api";
import { count } from "@/format";

// How active a lead is (src-tauri/src/priority.rs), as the Runs screen names and explains each
// tier: a run checks them in this order, so a tight budget reaches the first and not the last.
export const TIER_LABELS: Record<Tier, { name: string; detail: string }> = {
	fresh: { name: "Fresh", detail: "Never checked: asked for their latest post" },
	active: { name: "Active", detail: "Posted in the last 14 days" },
	quiet: { name: "Quiet", detail: "Last posted 15 to 60 days ago" },
	dormant: { name: "Dormant", detail: "Nothing for over 60 days, or never" },
};

// How far the budget went in each tier, one row each, in the order runs check them: for a run's
// report and for a day of the budget's coverage alike.
//
//   Fresh    Never checked: asked for their latest post    12 of 12    100%
//   ████████████████████
//   Quiet    Last posted 15 to 60 days ago                 80 of 200    40%
//   ████████░░░░░░░░░░░░
export function TierBars({ tiers }: { tiers: readonly TierShare[] }) {
	return (
		<ul className="flex flex-col gap-2">
			{tiers.map((tier) => (
				<TierRow key={tier.tier} tier={tier} />
			))}
		</ul>
	);
}

function TierRow({ tier }: { tier: TierShare }) {
	const label = TIER_LABELS[tier.tier];
	const percent = share(tier.checked, tier.planned);
	return (
		<li className="flex flex-col gap-1">
			<div className="flex items-baseline gap-2 text-body-sm">
				<span className="w-16 text-label-sm text-ink">{label.name}</span>
				<span className="flex-1 text-mute">{label.detail}</span>
				<span className="text-ink tabular-nums">
					{count(tier.checked)} of {count(tier.planned)}
				</span>
				<span className="w-10 text-end text-mute tabular-nums">{shown(percent)}</span>
			</div>
			<div className="h-1.5 w-full rounded-full bg-hairline-soft" aria-hidden>
				<div className="h-1.5 rounded-full bg-link" style={{ width: width(percent) }} />
			</div>
		</li>
	);
}

// What part of a tier was checked, as a whole percent; null for a tier with no leads planned.
//
// | checked, planned | share |
// | ---------------- | ----- |
// | 80, 200          | 40    |
// | 12, 12           | 100   |
// | 1, 3             | 33    |
// | 0, 0             | null  |
export function share(checked: number, planned: number): number | null {
	if (planned === 0) return null;
	return Math.round((checked / planned) * 100);
}

// A share as the row shows it: "40%", or "–" for a tier with no leads planned.
function shown(percent: number | null): string {
	if (percent === null) return "–";
	return `${percent}%`;
}

// The bar's length: none for a tier with no leads planned, as there was nothing to check.
function width(percent: number | null): string {
	if (percent === null) return "0%";
	return `${percent}%`;
}
