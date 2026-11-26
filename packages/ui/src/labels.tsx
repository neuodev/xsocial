import type { Stage } from "@xsocial/common";
import { cva, cx } from "class-variance-authority";

import { STAGE_NAMES, StageIcon } from "@/stages";

// How much an activity matters, as the desktop app ranks it (`Importance` in
// src-tauri/src/models/activities.rs), from the most to the least.
export type Importance = "high" | "medium" | "low";

export const IMPORTANCE_NAMES: Record<Importance, string> = {
	high: "High",
	medium: "Medium",
	low: "Low",
};

// A small full pill. An importance steps down DESIGN.md's ink-to-grey ladder so the eye finds
// high first: ink filled for high, a hairline with body text for medium, a hairline with faint
// text for low. A tag is a soft grey pill. The lead's stage is a hairline pill led by its
// coloured icon (stages.tsx), as Linear's status chip: the one colour in the row.
const labelPill = cva("inline-flex h-5 items-center rounded-full border px-2 text-body-sm", {
	variants: {
		look: {
			high: "border-primary bg-primary text-on-primary",
			medium: "border-hairline text-body",
			low: "border-hairline text-faint",
			tag: "border-transparent bg-hairline-soft text-body",
			stage: "gap-1.5 border-hairline text-body",
		},
	},
});

// An activity's chips, in one row, as Linear lays out an issue's properties on its card: its
// lead's stage, its importance, then its tags: "[◑ Warm] [High] [Funding] [Launch]". Nothing
// for an activity with none of them. Tag names are the user's, in any language, so each takes
// `dir="auto"`. `className` places the row in its card (its margin), so a card without chips
// keeps no empty gap.
export function Labels({
	stage,
	importance,
	tags,
	className,
}: {
	// The lead's stage (docs/warm.md); null until first decided.
	stage: Stage | null;
	importance: Importance | null;
	tags: string[];
	className?: string;
}) {
	if (stage === null && importance === null && tags.length === 0) return null;
	return (
		<ul
			aria-label="Stage, importance and tags"
			className={cx("flex flex-wrap items-center gap-1.5", className)}
		>
			<StageChip stage={stage} />
			<ImportancePill importance={importance} />
			{tags.map((tag) => (
				<TagPill key={tag} tag={tag} />
			))}
		</ul>
	);
}

// How many of the three bars each level fills, from the shortest up.
const FILLED_BARS_BY_IMPORTANCE: Record<Importance, number> = { high: 3, medium: 2, low: 1 };

// The bars' heights, shortest first: 6, 9 and 12px in a 12px box, so filled or not they make
// one rising step.
const BAR_HEIGHTS = ["h-1.5", "h-2.25", "h-3"] as const;

// One bar: its height, then filled in the body grey, or a hairline when not.
const importanceBar = cva("w-0.75 rounded-full", {
	variants: {
		height: { "h-1.5": "h-1.5", "h-2.25": "h-2.25", "h-3": "h-3" },
		filled: { true: "bg-body", false: "bg-hairline" },
	},
});

// An importance as Linear draws a priority: three rising bars, as many filled in the body grey as
// it ranks, the rest a hairline. Decorative: the level's name goes beside it.
//
//   high ▂▄▆   medium ▂▄▫   low ▂▫▫
export function ImportanceBars({ importance }: { importance: Importance }) {
	return (
		<span aria-hidden="true" className="flex h-3 shrink-0 items-end gap-0.5">
			{BAR_HEIGHTS.map((height, place) => (
				<span
					key={height}
					className={importanceBar({
						height,
						filled: place < FILLED_BARS_BY_IMPORTANCE[importance],
					})}
				/>
			))}
		</span>
	);
}

// The lead's stage, its coloured icon then its name: "◑ Warm"; nothing until first decided.
function StageChip({ stage }: { stage: Stage | null }) {
	if (stage === null) return null;
	return (
		<li className={labelPill({ look: "stage" })}>
			<StageIcon stage={stage} size="sm" />
			{STAGE_NAMES[stage]}
			<span className="sr-only"> stage</span>
		</li>
	);
}

function ImportancePill({ importance }: { importance: Importance | null }) {
	if (importance === null) return null;
	return (
		<li className={labelPill({ look: importance })}>
			{IMPORTANCE_NAMES[importance]}
			<span className="sr-only"> importance</span>
		</li>
	);
}

function TagPill({ tag }: { tag: string }) {
	return (
		<li dir="auto" className={labelPill({ look: "tag" })}>
			{tag}
		</li>
	);
}
