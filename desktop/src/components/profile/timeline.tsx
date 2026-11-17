import type { LeadId } from "@xsocial/common";
import { Clamped, More, REACTION_LOOKS, Skeleton } from "@xsocial/ui";
import { MessageCircleReply, ThumbsUp } from "lucide-react";
import type { ReactNode } from "react";

import { api, type ActivityCard as Card, type Response } from "@/api";
import { Section } from "@/components/analytics/section";
import { Unavailable } from "@/components/common/unavailable";
import { ActivityCard } from "@/components/feed/activity";
import { Engaged } from "@/components/feed/engaged";
import { ACTIVITY_CARD_TOPICS } from "@/components/feed/review";
import { ago, date } from "@/format";
import type { Loaded } from "@/hooks/command";
import { type Pages, usePages } from "@/hooks/pages";

// A lead's activities, the latest done first, each as the feed shows it, then your engagements
// with it on LinkedIn and the responses to them; a page at a time as the list scrolls
// (hooks/pages.ts).
export function Timeline({ leadId }: { leadId: LeadId }) {
	const [cards, more] = usePages(
		async (from) => {
			const page = await api.leadActivities(leadId, from);
			return { items: page.activities, next: page.next, total: null };
		},
		leadId,
		{ id: (card) => card.activity.id, topics: ACTIVITY_CARD_TOPICS },
	);
	return (
		<Section
			title="Activities"
			look="open"
			help="The latest first, each with your engagements and the responses to them."
		>
			<Cards cards={cards} onMore={more} />
		</Section>
	);
}

function Cards({ cards, onMore }: { cards: Loaded<Pages<Card>>; onMore: (from: string) => void }) {
	if (cards.state === "loading") return <CardsSkeleton />;
	if (cards.state === "failed") return <Unavailable what="their activities" />;
	if (cards.data.items.length === 0) {
		return (
			<p className="py-6 text-center text-body-md text-mute">
				Nothing of theirs collected yet. Their activities show here after a run checks them.
			</p>
		);
	}
	return (
		<div className="flex flex-col gap-4">
			{cards.data.items.map((card) => (
				<TimelineCard key={card.activity.id} card={card} />
			))}
			<More next={cards.data.next} onMore={onMore}>
				<CardsSkeleton />
			</More>
		</div>
	);
}

// Two cards in the shape of activities.
function CardsSkeleton() {
	return (
		<div className="flex flex-col gap-4">
			<Skeleton className="h-40 w-full rounded-md" label="Loading their activities" />
			<Skeleton className="h-40 w-full rounded-md" />
		</div>
	);
}

//   the activity
//   ─ Your engagements: what you did on it
//   ─ Responses: who responded to your comment, and how
function TimelineCard({ card }: { card: Card }) {
	return (
		<ActivityCard activity={card.activity}>
			<Part>
				<Engaged engagements={card.engagements} title="Your engagements" />
			</Part>
			<Part>
				<Responses responses={card.responses} />
			</Part>
		</ActivityCard>
	);
}

// A section of the card below a hairline; one that renders nothing leaves the wrapper empty,
// which `empty:hidden` hides, rule and all.
function Part({ children }: { children: ReactNode }) {
	return <div className="mt-4 border-hairline border-t pt-4 empty:hidden">{children}</div>;
}

// The responses to your comment on the activity, the earliest first, the lead's own marked;
// nothing when there are none.
//
//   👍 Jane Doe (the lead) responded with a like · 2 days ago
//   ↩ Sam Lee responded with a reply: "Agreed!" · yesterday
function Responses({ responses }: { responses: Response[] }) {
	if (responses.length === 0) return null;
	return (
		<section className="flex flex-col gap-2">
			<h3 className="font-mono text-eyebrow text-mute uppercase">Responses</h3>
			<ul className="flex flex-col gap-2">
				{responses.map((response) => (
					<ResponseLine key={response.id} response={response} />
				))}
			</ul>
		</section>
	);
}

function ResponseLine({ response }: { response: Response }) {
	return (
		<li className="flex items-start gap-3">
			<ResponseIcon response={response} />
			<div className="flex min-w-0 flex-1 flex-col gap-1">
				<span className="text-body-md text-ink">
					<bdi>{response.by.name}</bdi>
					<ByLead byLead={response.byLead} /> {responseVerb(response)}
				</span>
				<ReplyText response={response} />
				<span className="text-body-sm text-mute" title={date(response.madeAt)}>
					{ago(response.madeAt, Date.now())}
				</span>
			</div>
		</li>
	);
}

// " (the lead)" after the name on the lead's own response, so it stands out from others'.
function ByLead({ byLead }: { byLead: boolean }) {
	if (!byLead) return null;
	return <span className="text-mute"> (the lead)</span>;
}

// How someone responded: "responded with a like", "responded with Celebrate", "responded" when
// LinkedIn did not say how, or "responded with a reply".
export function responseVerb(response: Response): string {
	if (response.part === "reply") return "responded with a reply";
	if (response.reaction === null) return "responded";
	if (response.reaction === "like") return "responded with a like";
	return `responded with ${REACTION_LOOKS[response.reaction].label}`;
}

function ResponseIcon({ response }: { response: Response }) {
	const className = "mt-0.5 size-4 shrink-0 text-mute";
	if (response.part === "reply") {
		return <MessageCircleReply aria-hidden="true" className={className} />;
	}
	if (response.reaction === null) return <ThumbsUp aria-hidden="true" className={className} />;
	const { Icon } = REACTION_LOOKS[response.reaction];
	return <Icon aria-hidden="true" className={className} />;
}

// What a reply said, as far as the notification told it; nothing for a reaction.
function ReplyText({ response }: { response: Response }) {
	if (response.part !== "reply") return null;
	return <Clamped text={response.text} lines={3} className="text-body-md text-body" />;
}
