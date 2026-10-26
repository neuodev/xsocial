import { REACTION_LOOKS } from "@xsocial/ui";
import { MessageSquare, Repeat2, SmilePlus } from "lucide-react";
import type { ReactNode } from "react";

import type { EngagementCounts as EngagementData, Reaction } from "@/api";
import { ago, count, date } from "@/format";

// How many kinds of reaction lead the reactions' count, the most given first.
const KINDS_SHOWN = 3;

// How a post is doing, as one quiet line of icons and numbers at its foot, Linear-style, to get
// a feeling for how it performs: its reactions (the icons of the kinds most given, each one's
// share on hover, then the total), its comments and its reposts, and at the far side when they
// were counted.
//
//   👍♥🤝 370   💬 21   ⟳ 6                                         counted 2 hr ago
//
// Under a repost, it sits in the original's box, whose counts these are. They are as a run last
// found the post (`countedAt`), not live: a post counted an hour after it went up has had little
// time to gather any. Nothing for a comment, or a post collected without counts.
export function Engagement({ engagement }: { engagement: EngagementData | null }) {
	if (engagement === null) return null;
	return (
		<section
			aria-label="How the post is doing"
			className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 text-body-sm text-mute"
		>
			<Count value={engagement.reactions} one="reaction" many="reactions">
				<Kinds engagement={engagement} />
			</Count>
			<Count value={engagement.comments} one="comment" many="comments">
				<MessageSquare aria-hidden="true" className="size-3.5" />
			</Count>
			<Count value={engagement.shares} one="repost" many="reposts">
				<Repeat2 aria-hidden="true" className="size-3.5" />
			</Count>
			<span className="ms-auto text-faint" title={date(engagement.countedAt)}>
				counted {ago(engagement.countedAt, Date.now())}
			</span>
		</section>
	);
}

// One count after its icon, the number in the body grey; what it counts is said on hover and to
// screen readers: "21 comments".
function Count({
	value,
	one,
	many,
	children,
}: {
	value: number;
	one: string;
	many: string;
	children: ReactNode;
}) {
	const counted = `${count(value)} ${value === 1 ? one : many}`;
	return (
		<span title={counted} className="flex items-center gap-1.5">
			{children}
			<span aria-hidden="true" className="text-body tabular-nums">
				{count(value)}
			</span>
			<span className="sr-only">{counted}</span>
		</span>
	);
}

// The icons of the kinds of reaction most given, side by side; a plain reaction icon for a post
// counted without its kinds.
function Kinds({ engagement }: { engagement: EngagementData }) {
	if (engagement.kinds.length === 0) return <SmilePlus aria-hidden="true" className="size-3.5" />;
	return (
		<ul className="flex items-center gap-0.5" aria-label="Reactions by kind">
			{engagement.kinds.slice(0, KINDS_SHOWN).map((kind) => (
				<Kind key={kind.reaction} kind={kind} total={engagement.reactions} />
			))}
		</ul>
	);
}

// One kind of reaction as its icon; its name, count and share on hover.
//
//   👍      (hover: "Like: 256 of 370, 69%")
function Kind({ kind, total }: { kind: { reaction: Reaction; count: number }; total: number }) {
	const { label, Icon } = REACTION_LOOKS[kind.reaction];
	const said = `${label}: ${count(kind.count)} of ${count(total)}, ${share(kind.count, total)}`;
	return (
		<li title={said} className="flex text-body">
			<Icon aria-hidden="true" className="size-3.5" />
			<span className="sr-only">{said}</span>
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
