import { Avatar, IMPORTANCE_NAMES, More, Skeleton } from "@xsocial/ui";
import { type ReactNode, useEffect, useRef } from "react";

import type { Activity } from "@/api";
import { action } from "@/components/feed/activity";
import { ago, leadLabel } from "@/format";
import { useOpenItem } from "@/hooks/open";
import type { Pages } from "@/hooks/pages";

// A list worked one item at a time, Linear's Inbox: the list on the left, one dense row each
// (`row`, ActivityRow for an activity), and the one open on the right (`detail`), filling the
// rest of the panel, each scrolling on its own. To review lists activities in it (review.tsx),
// Schedules what Xsocial sends (schedules.tsx).
//
//   (NA) Nervana Atef      3d │ the item open, all of it, and what to do with it
//   ● Medium · Posted          │
//   100000% Agree. NEVER un…   │
//   ───────────────────────────│
//   (OM) Omar Mostafa      5h │
//
// The first opens at first; a click opens another, and J or ↓, K or ↑ move down and up the list
// while the typing is not in a field. Once the one open leaves the list (settled, snoozed, sent),
// the one after it opens in its place (hooks/open.ts), so the list is worked down to empty. The
// list loads a page at a time as it scrolls (More). `idOf` names an item uniquely in the list.
export function Inbox<Item>({
	label,
	pages,
	onMore,
	idOf,
	row,
	detail,
}: {
	// What the list holds, for screen readers: "Activities".
	label: string;
	pages: Pages<Item>;
	onMore: (from: string) => void;
	idOf: (item: Item) => string;
	row: (item: Item) => ReactNode;
	detail: (item: Item) => ReactNode;
}) {
	const [open, setWanted] = useOpenItem(pages.items.map(idOf));
	const shown = pages.items.find((item) => idOf(item) === open);

	return (
		<div className="flex min-h-0 flex-1">
			<ul aria-label={label} className="w-88 shrink-0 overflow-y-auto border-hairline border-e">
				{pages.items.map((item) => (
					<Row key={idOf(item)} open={idOf(item) === open} onOpen={() => setWanted(idOf(item))}>
						{row(item)}
					</Row>
				))}
				<More next={pages.next} onMore={onMore}>
					<RowSkeleton />
				</More>
			</ul>
			<Open id={open} item={shown} detail={detail} />
		</div>
	);
}

// The item open, scrolling on its own at a readable width; keyed by it, so another opens at its
// top with its composer afresh.
function Open<Item>({
	id,
	item,
	detail,
}: {
	id: string | null;
	item: Item | undefined;
	detail: (item: Item) => ReactNode;
}) {
	if (item === undefined) return null;
	return (
		<div key={id} className="min-w-0 flex-1 overflow-y-auto">
			<div className="mx-auto max-w-2xl px-8 pt-6">{detail(item)}</div>
		</div>
	);
}

// One item in the list, its lines (`children`) stacked in a button: filled while open, and
// scrolled into view as the keys move to it.
function Row({
	open,
	onOpen,
	children,
}: {
	open: boolean;
	onOpen: () => void;
	children: ReactNode;
}) {
	const row = useRef<HTMLButtonElement>(null);
	useEffect(() => {
		if (open) row.current?.scrollIntoView({ block: "nearest" });
	}, [open]);
	return (
		<li className="border-hairline border-b">
			<button
				ref={row}
				type="button"
				aria-current={open ? "true" : undefined}
				onClick={onOpen}
				className={`flex w-full cursor-pointer flex-col gap-1 px-4 py-3 text-start transition-colors ${rowColor(open)}`}
			>
				{children}
			</button>
		</li>
	);
}

// The open row filled; the rest lighter on hover.
function rowColor(open: boolean): string {
	if (open) return "bg-hairline";
	return "hover:bg-hairline-soft";
}

// A row's first line: the lead's picture and name, and at its end `aside` (how long ago).
// Shared by every list in an inbox, so their rows line up alike.
export function RowLead({ activity, aside }: { activity: Activity; aside: ReactNode }) {
	const name = leadLabel({ name: activity.leadName, linkedinUrl: activity.leadUrl });
	return (
		<span className="flex items-center gap-2">
			<Avatar label={name} url={activity.leadPicture} size="sm" />
			<span className="min-w-0 flex-1 truncate text-label-sm text-ink">
				<bdi>{name}</bdi>
			</span>
			{aside}
		</span>
	);
}

// One activity's row, in three lines: the lead and how long ago; its importance, as a dot on
// DESIGN.md's ink-to-grey ladder, and what they did; the first of their words.
//
//   (NA) Nervana Atef                 3d
//   ● Medium · Posted
//   100000% Agree. NEVER underestimate…
export function ActivityRow({ activity }: { activity: Activity }) {
	return (
		<>
			<RowLead activity={activity} aside={<When activity={activity} />} />
			<span className="flex items-center gap-1.5 text-body-sm text-mute">
				<Level activity={activity} />
				{action(activity)}
			</span>
			<span dir="auto" className="truncate text-body-sm text-body">
				{wordsOf(activity)}
			</span>
		</>
	);
}

// How long ago the lead did it, or found, for one without a date.
function When({ activity }: { activity: Activity }) {
	const done = activity.occurredAt === null ? activity.createdAt : activity.occurredAt;
	return <span className="shrink-0 text-body-sm text-faint">{ago(done, Date.now())}</span>;
}

// The importance's dot and name, then a dot between it and what they did; nothing unranked.
function Level({ activity }: { activity: Activity }) {
	if (activity.importance === null) return null;
	return (
		<>
			<span aria-hidden="true" className={`size-2 rounded-full ${DOTS[activity.importance]}`} />
			{IMPORTANCE_NAMES[activity.importance]} ·
		</>
	);
}

// The ladder Labels draws importance on: ink for high, grey for medium, a hairline for low.
const DOTS = { high: "bg-ink", medium: "bg-mute", low: "bg-hairline" };

// What the activity says, on one line: the lead's words, else the post it is on's; nothing for
// one with neither (a photo alone).
//
// | text                 | target's text | words           |
// | -------------------- | ------------- | --------------- |
// | "Agree.\n\nSo true"  | any           | Agree. So true  |
// | none                 | "Big news"    | Big news        |
// | none                 | none          | ""              |
export function wordsOf(activity: Pick<Activity, "text" | "target">): string {
	return oneLine(saidIn(activity));
}

function saidIn({ text, target }: Pick<Activity, "text" | "target">): string {
	if (text !== null) return text;
	if (target !== null && target.text !== null) return target.text;
	return "";
}

function oneLine(words: string): string {
	return words.replace(/\s+/g, " ").trim();
}

// A row's shape while the next page loads.
function RowSkeleton() {
	return (
		<div className="flex flex-col gap-2 border-hairline border-b px-4 py-3">
			<Skeleton className="h-4 w-2/3" label="Loading more" />
			<Skeleton className="h-3 w-1/3" />
			<Skeleton className="h-3 w-full" />
		</div>
	);
}

// The inbox's shape while it loads: a few rows, and an activity beside them. As tall as the
// screen, as the inbox is, so the divider between them runs to the foot, whatever holds it (a
// screen's column, or the screen's panel itself).
export function InboxSkeleton({ label }: { label: string }) {
	return (
		<div className="flex h-full min-h-0 flex-1">
			<div className="w-88 shrink-0 border-hairline border-e">
				<span className="sr-only">{label}</span>
				<RowSkeleton />
				<RowSkeleton />
				<RowSkeleton />
			</div>
			<div className="flex flex-1 flex-col gap-3 px-8 pt-6">
				<Skeleton className="h-10 w-1/2" />
				<Skeleton className="h-4 w-full" />
				<Skeleton className="h-64 w-full rounded-md" />
			</div>
		</div>
	);
}
