import { Tabs } from "@xsocial/ui";
import type { ReactNode } from "react";

import type { Status } from "@/api";
import { VIEW_LABELS, type Viewed, type Views } from "@/components/navigation";
import type { Loaded } from "@/hooks/command";

// The toolbar under the panel's bar, Linear's (DESIGN.md's layout: header, toolbar, content): a
// page's view tabs at its start, and at its end the buttons narrowing the view open (the filter
// button, feed/filters.tsx). The bar above keeps the path alone.
//
//   Leads › Activities
//   ─────────────────────────────────────────────────────────────────
//   (To review 3) ( Writing 1 ) ( Feed )                (High ✕)  (≡)
//   the view
export function Toolbar({ start, end }: { start: ReactNode; end: ReactNode }) {
	return (
		<div className="flex h-11 shrink-0 items-center gap-2 px-3">
			{start}
			<div className="ms-auto flex items-center gap-2">{end}</div>
		</div>
	);
}

// A page's views as Linear's tabs (@xsocial/ui's `Tabs`), each with its count where it has one.
//
//   (To review 3) ( Writing 1 ) ( Feed )
//   ( Queue 2 ) ( Published ) ( Failed 1 )
export function ViewTabs<P extends Viewed>({
	page,
	open,
	status,
	onView,
}: {
	page: P;
	open: Views[P];
	status: Loaded<Status>;
	onView: (view: Views[P]) => void;
}) {
	const views: { view: Views[P]; label: string }[] = VIEW_LABELS[page];
	const tabs = views.map((each) => ({
		value: each.view,
		label: each.label,
		count: viewCount(each.view, status),
	}));
	return <Tabs label="Views" tabs={tabs} open={open} onOpen={onView} />;
}

// The number a view's tab shows: the activities to review, the suggestions on their way (or
// failed), the schedules queued and those that failed; none for the others, or while the status
// loads.
//
// | view    | app status                         | count |
// | ------- | ---------------------------------- | ----- |
// | review  | `{ toReview: { total: 4, … } }`    | 4     |
// | writing | `{ writing: 1, failedWriting: 2 }` | 3     |
// | queue   | `{ queued: 3 }`                    | 3     |
// | failed  | `{ failed: 1 }`                    | 1     |
// | feed    | any                                | none  |
function viewCount(view: string, status: Loaded<Status>): number | null {
	if (status.state !== "ready") return null;
	const { toReview, writing, failedWriting, queued, failed } = status.data;
	if (view === "review") return toReview.total;
	if (view === "writing") return writing + failedWriting;
	if (view === "queue") return queued;
	if (view === "failed") return failed;
	return null;
}
