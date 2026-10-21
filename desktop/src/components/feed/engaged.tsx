import { Clamped, REACTION_LOOKS } from "@xsocial/ui";
import { MessageSquare, Repeat2 } from "lucide-react";

import type { Engagement, EngagementSource } from "@/api";
import { ago, date } from "@/format";

// Who made an engagement, as its line says it: the app through Publora, or the user by hand, as
// something told the app.
const SOURCES: Record<EngagementSource, string> = {
	schedule: "by Xsocial",
	extension: "by you, seen by the extension",
	claude: "by you, as you told Xsocial",
	manual: "by you, recorded in Xsocial",
};

// What was done on LinkedIn on an activity, the earliest first, one line each, with who did it
// and when (the exact time on hover):
//
//   👍 Liked, by you, seen by the extension · 3 hr. ago
//   💬 "Well said, Jane!", by Xsocial · 2 hr. ago
//
// A reaction taken back since stays, struck through. Nothing when nothing was done yet. `title`
// heads the list: "Done on LinkedIn" in the feed, "Your engagements" on a lead's profile.
export function Engaged({
	engagements,
	title = "Done on LinkedIn",
}: {
	engagements: Engagement[];
	title?: string;
}) {
	if (engagements.length === 0) return null;
	return (
		<section className="flex flex-col gap-2">
			<h3 className="font-mono text-eyebrow text-mute uppercase">{title}</h3>
			<ul className="flex flex-col gap-2">
				{engagements.map((engagement) => (
					<Line key={engagement.id} engagement={engagement} />
				))}
			</ul>
		</section>
	);
}

function Line({ engagement }: { engagement: Engagement }) {
	const taken = engagement.undoneAt === null ? "" : "line-through opacity-60";
	return (
		<li className={`flex items-start gap-3 ${taken}`}>
			<Icon engagement={engagement} />
			<div className="flex min-w-0 flex-1 flex-col gap-1">
				<What engagement={engagement} />
				<span className="text-body-sm text-mute" title={date(engagement.madeAt)}>
					{SOURCES[engagement.source]} · {ago(engagement.madeAt, Date.now())}
				</span>
			</div>
		</li>
	);
}

function Icon({ engagement }: { engagement: Engagement }) {
	const className = "mt-0.5 size-4 shrink-0 text-mute";
	if (engagement.part === "reaction") {
		const { Icon: Reaction } = REACTION_LOOKS[engagement.reaction];
		return <Reaction aria-hidden="true" className={className} />;
	}
	if (engagement.part === "repost") return <Repeat2 aria-hidden="true" className={className} />;
	return <MessageSquare aria-hidden="true" className={className} />;
}

// "Reacted with Like", "Reposted it", or the comment's own words.
function What({ engagement }: { engagement: Engagement }) {
	if (engagement.part === "reaction") {
		return (
			<span className="text-body-md text-ink">
				Reacted with {REACTION_LOOKS[engagement.reaction].label}
			</span>
		);
	}
	if (engagement.part === "repost")
		return <span className="text-body-md text-ink">Reposted it</span>;
	return <Clamped text={engagement.text} lines={3} className="text-body-md text-ink" />;
}
