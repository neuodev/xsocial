import type { Engagement as EngagementData, Reaction } from "@/api";
import { REACTION_LOOKS } from "@/components/common/reaction";
import { ago, count, date } from "@/format";

// How a post is doing, under it, behind a hairline rule, to get a feeling for how it performs:
//
//   370 reactions · 21 comments · 6 reposts                 counted 2 hr ago
//   (👍 256 69%) (♥ 54 15%) (🤝 51 14%) (🎉 9 2%)
//
// Its reactions by kind are pills, the most given first, each with its share of all reactions.
// For a repost, the counts are the original post's, and say so. They are as a run last found
// the post (`countedAt`), not live: a post counted an hour after it went up has had little time
// to gather any. Nothing for a comment, or a post collected without counts.
export function Engagement({
	engagement,
	repost,
}: {
	engagement: EngagementData | null;
	repost: boolean;
}) {
	if (engagement === null) return null;
	return (
		<section
			aria-label="How the post is doing"
			className="mt-3 flex flex-col gap-2 border-hairline border-t pt-3"
		>
			<Totals engagement={engagement} repost={repost} />
			<Kinds engagement={engagement} />
		</section>
	);
}

function Totals({ engagement, repost }: { engagement: EngagementData; repost: boolean }) {
	return (
		<div className="flex flex-wrap items-baseline gap-x-3 gap-y-1 text-body-sm text-mute">
			<Original repost={repost} />
			<Total value={engagement.reactions} one="reaction" many="reactions" />
			<Total value={engagement.comments} one="comment" many="comments" />
			<Total value={engagement.shares} one="repost" many="reposts" />
			<span className="ms-auto text-faint" title={date(engagement.countedAt)}>
				counted {ago(engagement.countedAt, Date.now())}
			</span>
		</div>
	);
}

// "Original post:", ahead of a repost's counts, which are not the lead's.
function Original({ repost }: { repost: boolean }) {
	if (!repost) return null;
	return <span>Original post:</span>;
}

// "1,240 reactions", the number in ink so the counts stand out of the line.
function Total({ value, one, many }: { value: number; one: string; many: string }) {
	return (
		<span>
			<span className="text-ink tabular-nums">{count(value)}</span> {value === 1 ? one : many}
		</span>
	);
}

function Kinds({ engagement }: { engagement: EngagementData }) {
	if (engagement.kinds.length === 0) return null;
	return (
		<ul className="flex flex-wrap gap-2" aria-label="Reactions by kind">
			{engagement.kinds.map((kind) => (
				<Kind key={kind.reaction} kind={kind} total={engagement.reactions} />
			))}
		</ul>
	);
}

// One kind of reaction as a pill: its icon, how many gave it, and their share of all reactions.
function Kind({ kind, total }: { kind: { reaction: Reaction; count: number }; total: number }) {
	const { label, Icon } = REACTION_LOOKS[kind.reaction];
	const percent = share(kind.count, total);
	return (
		<li
			title={`${label}: ${count(kind.count)} of ${count(total)}`}
			className="flex items-center gap-1.5 rounded-full border border-hairline px-2.5 py-0.5 text-body-sm text-body tabular-nums"
		>
			<Icon aria-hidden="true" className="size-3.5 text-ink" />
			<span className="sr-only">{label}</span>
			{count(kind.count)}
			<span className="text-faint">{percent}</span>
		</li>
	);
}

// A kind's share of all reactions, rounded to a whole percent; under 1% shows as "<1%" rather
// than a misleading 0.
//
// | part, total | share   |
// | ----------- | ------- |
// | 256, 370    | `"69%"` |
// | 1, 370      | `"<1%"` |
// | 3, 0        | `""`    |
export function share(part: number, total: number): string {
	if (total <= 0) return "";
	const percent = Math.round((part / total) * 100);
	if (percent < 1) return "<1%";
	return `${percent}%`;
}
