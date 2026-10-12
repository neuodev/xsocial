import { Page, Pill, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { api, type ProposalCard, type ProposalStatus, type Status } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Proposal } from "@/components/proposals/proposal";
import { type Loaded, useCommand } from "@/hooks/command";

// The views of the list, in the order a proposal moves through them: what waits for the user
// first, then what Claude is writing, what is queued to publish, and the rest.
const ORDER: ProposalStatus[] = [
	"proposed",
	"writing",
	"queued",
	"published",
	"failed",
	"declined",
];

const VIEWS: Record<ProposalStatus, { label: string; empty: string }> = {
	proposed: {
		label: "To review",
		empty: "Nothing to review. New proposals arrive after each run finds new posts and comments.",
	},
	writing: { label: "Writing", empty: "Xsocial is not writing anything right now." },
	queued: { label: "Queued", empty: "Nothing is waiting to be published." },
	published: { label: "Published", empty: "Nothing published yet." },
	failed: { label: "Failed", empty: "Nothing failed." },
	declined: { label: "Declined", empty: "Nothing declined." },
};

// The Proposals screen: for each new post or comment of a lead, Claude proposes three comments
// or replies and marks its pick; the user approves one, edited or not, or declines them. One
// status at a time, picked with pills, "To review" first. The pills of what is still to happen
// show how many are there ("To review 4", "Writing 2", "Queued 3"), from the app's status.
export function Proposals({ app }: { app: Loaded<Status> }) {
	const [status, setStatus] = useState<ProposalStatus>("proposed");
	const [cards] = useCommand(() => api.proposals(status), status);

	return (
		<Page eyebrow="Xsocial proposes, you approve" title="Proposals">
			<div className="flex flex-wrap gap-2">
				{ORDER.map((item) => (
					<Pill
						key={item}
						label={VIEWS[item].label}
						active={item === status}
						count={countOf(item, app)}
						onClick={() => setStatus(item)}
					/>
				))}
			</div>
			<List cards={cards} empty={VIEWS[status].empty} />
		</Page>
	);
}

// How many proposals a pill's status holds, for the ones the app's status counts: waiting for
// review, being written, approved and waiting to be published, and failed and waiting to be
// retried or declined. None for the others, or while it loads.
//
// | status     | app status                                           | count     |
// | ---------- | ---------------------------------------------------- | --------- |
// | `queued`   | `{ queued: 3, toReview: 4, writing: 1, failed: 2 }`  | 3         |
// | `proposed` | `{ queued: 3, toReview: 4, writing: 1, failed: 2 }`  | 4         |
// | `writing`  | `{ queued: 3, toReview: 4, writing: 1, failed: 2 }`  | 1         |
// | `failed`   | `{ queued: 3, toReview: 4, writing: 1, failed: 2 }`  | 2         |
// | `declined` | any                                                  | undefined |
// | `queued`   | loading                                              | undefined |
function countOf(status: ProposalStatus, app: Loaded<Status>): number | undefined {
	if (app.state !== "ready") return undefined;
	if (status === "proposed") return app.data.toReview;
	if (status === "writing") return app.data.writing;
	if (status === "queued") return app.data.queued;
	if (status === "failed") return app.data.failed;
	return undefined;
}

function List({ cards, empty }: { cards: Loaded<ProposalCard[]>; empty: string }) {
	if (cards.state === "loading") return <ListSkeleton />;
	if (cards.state === "failed") return <Unavailable what="the proposals" />;
	if (cards.data.length === 0) {
		return <p className="py-8 text-center text-body-md text-mute">{empty}</p>;
	}
	return (
		<div className="flex flex-col gap-4">
			{cards.data.map((card) => (
				<Proposal key={card.proposal.id} card={card} />
			))}
		</div>
	);
}

function ListSkeleton() {
	return (
		<div className="flex flex-col gap-4">
			<Skeleton className="h-64 w-full rounded-md" label="Loading proposals" />
			<Skeleton className="h-64 w-full rounded-md" />
		</div>
	);
}
