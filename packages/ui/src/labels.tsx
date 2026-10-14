// How much an activity matters, as the desktop app ranks it (`Importance` in
// src-tauri/src/models/activities.rs), from the most to the least.
export type Importance = "high" | "medium" | "low";

// An importance is a small full pill, stepped down DESIGN.md's ink-to-grey ladder so the eye
// finds high first: ink filled for high, a hairline with body text for medium, a hairline with
// faint text for low. No colour: the system is a black-and-white duet.
const LOOKS: Record<Importance, { label: string; className: string }> = {
	high: { label: "High", className: "border-primary bg-primary text-on-primary" },
	medium: { label: "Medium", className: "border-hairline text-body" },
	low: { label: "Low", className: "border-hairline text-faint" },
};

const PILL = "inline-flex h-5 items-center rounded-full border px-2 text-body-sm";

// An activity's importance and tags, in one row, for its card in the window and the extension's
// panel alike: "[High] [Funding] [Launch]". Nothing for an activity neither ranked nor tagged.
// Tag names are the user's, in any language, so each takes `dir="auto"`. `className` places the
// row in its card (its margin), so a card without labels keeps no empty gap.
export function Labels({
	importance,
	tags,
	className,
}: {
	importance: Importance | null;
	tags: string[];
	className?: string;
}) {
	if (importance === null && tags.length === 0) return null;
	const classes = ["flex flex-wrap items-center gap-1.5", className].filter(Boolean).join(" ");
	return (
		<ul aria-label="Importance and tags" className={classes}>
			<ImportancePill importance={importance} />
			{tags.map((tag) => (
				<TagPill key={tag} tag={tag} />
			))}
		</ul>
	);
}

function ImportancePill({ importance }: { importance: Importance | null }) {
	if (importance === null) return null;
	const look = LOOKS[importance];
	return (
		<li className={`${PILL} ${look.className}`}>
			{look.label}
			<span className="sr-only"> importance</span>
		</li>
	);
}

function TagPill({ tag }: { tag: string }) {
	return (
		<li dir="auto" className={`${PILL} border-transparent bg-hairline-soft text-body`}>
			{tag}
		</li>
	);
}
