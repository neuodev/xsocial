import { type ActivityCard, postUrl } from "@xsocial/common";
import { Notice, Skeleton } from "@xsocial/ui";

import { explainEmpty, type Shown, tally, useNotified } from "@/panel/notified";
import {
	Answered,
	BESIDE_THE_PANEL,
	Engaged,
	Lead,
	Open,
	TO_POST,
} from "@/panel/views/review/card";
import { Outdated, Unreachable } from "@/panel/views/standing";

/**
 * The panel beside LinkedIn's notifications page: the leads' posts and comments the user
 * commented on that the page's notifications answer, in the page's order, each with what was
 * done on it and, under each of the user's comments, the reactions and replies it got. It
 * follows the page as LinkedIn adds notifications (notified.ts).
 */
export function Notifications({ tabId }: { tabId: number }) {
	const { shown, retry } = useNotified(tabId);
	return <Body shown={shown} retry={retry} />;
}

/** What the panel shows for where the page stands: skeletons, a failure, or the cards. */
function Body({ shown, retry }: { shown: Shown; retry: () => void }) {
	if (shown.state === "loading") return <Loading />;
	if (shown.state === "failed") return <Unreachable error={shown.error} retry={retry} />;
	if (shown.state === "outdated") return <Outdated advice={shown.advice} retry={retry} />;
	if (shown.cards.length === 0) return <Empty answers={shown.answers} />;
	return <Cards answers={shown.answers} cards={shown.cards} />;
}

/** The tally of the page's answers, then one card per lead activity they are on. */
function Cards({ answers, cards }: { answers: number; cards: ActivityCard[] }) {
	return (
		<div className="flex flex-col gap-3">
			<p className="px-1 text-body-sm text-mute">{tally(answers, cards.length)}</p>
			<ul className="flex flex-col gap-4">
				{cards.map((card) => (
					<Activity key={card.activity.id} card={card} />
				))}
			</ul>
		</div>
	);
}

/**
 * One of the leads' posts or comments, as the review card shows it, read top to bottom: the
 * lead, the post or comment, then what was done on it with the responses to the user's
 * comments. Nothing to settle or schedule here: the review is for that.
 */
function Activity({ card }: { card: ActivityCard }) {
	return (
		<li className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-4">
			<div className="flex items-start gap-2">
				<Lead activity={card.activity} />
				<Open url={postUrl(card.activity)} label={TO_POST} hint={BESIDE_THE_PANEL} />
			</div>
			<Answered activity={card.activity} />
			<Engaged engagements={card.engagements} responses={card.responses} />
		</li>
	);
}

/**
 * None of the page's notifications answers the user's comments on a lead's activity yet: the
 * panel keeps reading the page, so they show here once LinkedIn lists them.
 */
function Empty({ answers }: { answers: number }) {
	return (
		<Notice tone="info" title="Nothing about your leads here yet">
			{explainEmpty(answers)}
		</Notice>
	);
}

/** Two cards' shape while the page is read and the app answers: the lead, the post, what was done. */
function Loading() {
	return (
		<div className="flex flex-col gap-4">
			<span className="sr-only">Reading your notifications</span>
			<CardSkeleton />
			<CardSkeleton />
		</div>
	);
}

/** One card's shape: the lead's picture and name, the post, what was done. */
function CardSkeleton() {
	return (
		<div className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-4">
			<div className="flex items-center gap-3">
				<Skeleton className="size-9 rounded-full" />
				<Skeleton className="h-4 w-32" />
				<Skeleton className="ms-auto size-8 rounded-full" />
			</div>
			<Skeleton className="h-16 w-full" />
			<Skeleton className="h-10 w-full" />
		</div>
	);
}
