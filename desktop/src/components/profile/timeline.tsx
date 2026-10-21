import { Clamped, REACTION_LOOKS } from "@xsocial/ui";
import { MessageCircleReply, ThumbsUp } from "lucide-react";
import type { ReactNode } from "react";

import type { ActivityCard as Card, Response } from "@/api";
import { Section } from "@/components/analytics/section";
import { ActivityCard } from "@/components/feed/activity";
import { Engaged } from "@/components/feed/engaged";
import { ago, count, date } from "@/format";

// A lead's activities, the latest done first, each as the feed shows it, then your engagements
// with it on LinkedIn and the responses to them. At most the latest 50; a line under them says
// how many older ones there are.
export function Timeline({ cards, older }: { cards: Card[]; older: number }) {
	return (
		<Section
			title="Activities"
			help="The latest first, each with your engagements and the responses to them."
		>
			<Cards cards={cards} />
			<Older older={older} />
		</Section>
	);
}

function Cards({ cards }: { cards: Card[] }) {
	if (cards.length === 0) {
		return (
			<p className="py-6 text-center text-body-md text-mute">
				Nothing of theirs collected yet. Their activities show here after a run checks them.
			</p>
		);
	}
	return (
		<div className="flex flex-col gap-4">
			{cards.map((card) => (
				<TimelineCard key={card.activity.id} card={card} />
			))}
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
	return <div className="mt-5 border-hairline border-t pt-5 empty:hidden">{children}</div>;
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

// The line under the timeline when it leaves older activities out; nothing when it does not.
function Older({ older }: { older: number }) {
	if (older === 0) return null;
	return <p className="text-center text-body-sm text-mute">{olderText(older)}</p>;
}

// 1 → "Showing the latest 50; 1 older activity is not shown."; 12 → "…; 12 older activities are
// not shown."
export function olderText(older: number): string {
	if (older === 1) return "Showing the latest 50; 1 older activity is not shown.";
	return `Showing the latest 50; ${count(older)} older activities are not shown.`;
}
