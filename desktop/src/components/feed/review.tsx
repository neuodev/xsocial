import { IconButton, Skeleton } from "@xsocial/ui";
import { Check } from "lucide-react";
import { type ReactNode, useState } from "react";

import {
	type ActivityCard as ActivityCardData,
	api,
	attempt,
	type Proposal,
	type Schedule,
} from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { ActivityCard } from "@/components/feed/activity";
import { Composer } from "@/components/feed/composer";
import { Engaged } from "@/components/feed/engaged";
import { Transcript } from "@/components/proposals/transcript";
import { ScheduleLine } from "@/components/schedules/line";
import { useCommand } from "@/hooks/command";

// To review: the leads' activities Xsocial has written its suggestion for and the user has not
// settled, newest first. Each is one card holding all of it: the post or comment, what Xsocial
// suggests, what is scheduled for it and what was done on LinkedIn, and Settled, which takes it
// off the list for the next one. Refreshed whenever the app says something changed.
export function Review() {
	const [cards] = useCommand(api.review);
	if (cards.state === "loading") return <ReviewSkeleton />;
	if (cards.state === "failed") return <Unavailable what="what is to review" />;
	if (cards.data.length === 0) {
		return (
			<p className="py-12 text-center text-body-md text-mute">
				Nothing to review. New activity shows up here once Xsocial has written its suggestion for
				it, after each run.
			</p>
		);
	}
	return (
		<div className="flex flex-col gap-4">
			{cards.data.map((card) => (
				<ReviewCard key={card.activity.id} card={card} />
			))}
		</div>
	);
}

// One activity to review, read top to bottom, each part separated by a hairline:
//
//   the post or comment, the LinkedIn icon in its corner
//   ─ Xsocial's suggestion, with its transcript (advanced setting on), its buttons ending with
//     [✓], which settles the activity
//   ─ Scheduled: what the app will send, or sent
//   ─ Done on LinkedIn: what was done, by whom
function ReviewCard({ card }: { card: ActivityCardData }) {
	return (
		<ActivityCard activity={card.activity}>
			<Suggested proposal={card.proposal} card={card} />
			<Part>
				<Scheduled schedules={card.schedules} />
			</Part>
			<Part>
				<Engaged engagements={card.engagements} />
			</Part>
		</ActivityCard>
	);
}

// A section of the card below a hairline. Each section decides itself whether to render; one
// that renders nothing leaves the wrapper empty, which `empty:hidden` hides, rule and all.
function Part({ children }: { children: ReactNode }) {
	return <div className="mt-5 border-hairline border-t pt-5 empty:hidden">{children}</div>;
}

// What Xsocial suggests, to compose the engagement from (composer.tsx). Keyed by when the
// proposal last changed, so a revision Xsocial makes starts the composer afresh from it.
function Suggested({ proposal, card }: { proposal: Proposal | null; card: ActivityCardData }) {
	if (proposal === null) return null;
	return (
		<Part>
			<div className="flex justify-end">
				<Transcript proposalId={proposal.id} />
			</div>
			<Composer
				key={proposal.updatedAt}
				proposal={proposal}
				activity={card.activity}
				more={<Settle activityId={card.activity.id} />}
			/>
		</Part>
	);
}

// What the app will send for the activity, or sent, the earliest scheduled first. A cancelled
// one is left out: it never went out and never will.
function Scheduled({ schedules }: { schedules: Schedule[] }) {
	const shown = schedules.filter((schedule) => schedule.status !== "cancelled");
	if (shown.length === 0) return null;
	return (
		<section className="flex flex-col gap-2">
			<h3 className="font-mono text-eyebrow text-mute uppercase">Scheduled</h3>
			<ul className="flex flex-col gap-2">
				{shown.map((schedule) => (
					<ScheduleLine key={schedule.id} schedule={schedule} />
				))}
			</ul>
		</section>
	);
}

// Takes the activity off To review: the user engaged with it, or chose not to. What is still
// scheduled for it goes out all the same. Holds still while it goes.
function Settle({ activityId }: { activityId: string }) {
	const [busy, setBusy] = useState(false);
	async function settle() {
		setBusy(true);
		await attempt(() => api.settleActivity(activityId));
		setBusy(false);
	}
	return (
		<IconButton
			label="Settled"
			hint="Takes it off To review: you engaged with it, or chose not to. What is scheduled for it still goes out."
			icon={<Check aria-hidden="true" className="size-4" />}
			tone="outline"
			disabled={busy}
			onClick={settle}
		/>
	);
}

// Two cards in the shape of an activity with its suggestion.
function ReviewSkeleton() {
	return (
		<div className="flex flex-col gap-4">
			<Skeleton className="h-72 w-full rounded-md" label="Loading what is to review" />
			<Skeleton className="h-72 w-full rounded-md" />
		</div>
	);
}
