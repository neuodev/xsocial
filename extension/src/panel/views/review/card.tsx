import {
	type Activity,
	type ActivityCard,
	type Choice,
	type Engagement,
	type EngagementSource,
	type Part as PartSent,
	postUrl,
	type Response,
	type Schedule,
} from "@xsocial/common";
import {
	AgentIcon,
	Avatar,
	ago,
	Clamped,
	CopyButton,
	IconButton,
	Labels,
	REACTION_LOOKS,
	revisionDraft,
	useAgent,
} from "@xsocial/ui";
import {
	AlarmClock,
	Archive,
	ArchiveRestore,
	ArrowRight,
	Check,
	MessageSquare,
	Repeat2,
	Trash2,
	Undo2,
	UserPlus,
} from "lucide-react";
import { type ReactNode, useOptimistic, useState } from "react";

import { usePanelHost } from "@/panel/views/host";
import { Compose } from "@/panel/views/review/compose";
import type { Acts, Schedule as ScheduleIt, Shelf } from "@/panel/views/review/load";
import { type Queue, type Queued, queuedStanding, withQueued } from "@/panel/views/review/queued";
import { Responses } from "@/panel/views/review/responses";

const when = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

/** The words of the button that opens an activity's post (`Open`), in the tab beside the panel. */
export const TO_POST = "Go to the post";
/** The hint of a button opening an address in the extension's tab, beside the panel. */
export const BESIDE_THE_PANEL = "Opens it beside the panel.";

/** What a card takes. */
type CardProps = {
	/** The activity, with its proposal, schedules and engagements. */
	card: ActivityCard;
	/**
	 * The shelf it is listed on, null for To review itself: under Snoozed, Back to To review takes
	 * Snooze's place; under Archived, Unarchive and Delete take the place of the rest.
	 */
	shelf: Shelf | null;
	/** What its buttons do to it, each taking it off the list at once (load.ts). */
	acts: Acts;
	/** Schedules what the user composed under "Xsocial suggests" (compose.tsx). */
	schedule: ScheduleIt;
};

/**
 * One activity to review, as a to-do for the user on LinkedIn, read top to bottom:
 *
 *   (JD) Jane Doe · posted 2 hr. ago                     ✦ → 🗄 ⏰ ✓  ← small ghost icons
 *   [◑ Warm] [👤 Founder] [High] [Funding]: the lead's stage and tags, then how much the
 *   activity matters and its own tags, when it has any (@xsocial/ui's `Labels`)
 *   what it is about, in a line or two, then "Show post", which folds out the post (or the
 *   comment, under the post it is on); the post itself when Xsocial wrote no such line (`Gist`)
 *   ─ Xsocial suggests: why, then what to send, to change and schedule: the reaction and
 *     repost, one of its comments (or replies) to edit, Schedule, Post now and Copy (compose.tsx)
 *   ─ Scheduled: what the app will send for it, and what was just sent, queued (queued.ts)
 *   ─ Done on LinkedIn: what was done, by whom
 *
 * The icons open a warm lead's profile to connect with them (`ConnectLink`), open the agent on a
 * new chat about the proposal, to revise it together (as the desktop window's "Revise with
 * Xsocial" does), open the post in the tab beside the panel, then act on the activity as its
 * shelf allows (`Actions`): archive, snooze and settle it.
 */
export function Card({ card, shelf, acts, schedule }: CardProps) {
	const activity = card.activity;
	/** What its composer sent, shown at once under Scheduled until the list is read again. */
	const [queued, queue] = useOptimistic<Queued[], Queued>([], withQueued);
	return (
		<li className="flex flex-col gap-2.5 rounded-md border border-hairline bg-canvas-elevated px-4 py-3">
			<div className="flex items-center gap-2">
				<Lead activity={activity} />
				<div className="flex shrink-0 items-center gap-0.5">
					<ConnectLink activity={activity} />
					<Revise card={card} />
					<Open url={postUrl(activity)} label={TO_POST} hint={BESIDE_THE_PANEL} />
					<Actions shelf={shelf} until={activity.snoozedUntil} act={(name) => acts[name](card)} />
				</div>
			</div>
			<Labels
				stage={activity.leadStage}
				leadTags={activity.leadTags}
				importance={activity.importance}
				tags={activity.tags}
			/>
			<Gist activity={activity} />
			<Suggested card={card} schedule={schedule} queue={queue} />
			<Scheduled schedules={card.schedules} queued={queued} />
			<Engaged engagements={card.engagements} responses={card.responses} />
		</li>
	);
}

// The card's buttons acting on its activity, by the shelf it is on, each doing its act through
// `act`, which takes the card off the list at once (load.ts, `useReview`):
//
// | shelf    | buttons                                 |
// | -------- | --------------------------------------- |
// | none     | Archive, Snooze until tomorrow, Settled |
// | snoozed  | Archive, Back to To review, Settled     |
// | archived | Unarchive, Delete                       |
//
// Delete shows only under Archived, so deleting an activity takes two steps.
function Actions({
	shelf,
	until,
	act,
}: {
	shelf: Shelf | null;
	until: number | null;
	act: (name: keyof Acts) => void;
}) {
	if (shelf === "archived") {
		return (
			<>
				<IconButton
					label="Unarchive"
					hint="Puts it back in To review now."
					icon={<ArchiveRestore className="size-4" aria-hidden="true" />}
					size="sm"
					onClick={() => act("unarchive")}
				/>
				<IconButton
					label="Delete"
					hint="Deletes it for good: out of every list. A run never brings it back."
					icon={<Trash2 className="size-4" aria-hidden="true" />}
					size="sm"
					onClick={() => act("remove")}
				/>
			</>
		);
	}
	return (
		<>
			<IconButton
				label="Archive"
				hint="Takes it off To review, under Archived until you unarchive or delete it."
				icon={<Archive className="size-4" aria-hidden="true" />}
				size="sm"
				onClick={() => act("archive")}
			/>
			<SnoozeOrWake
				snoozed={shelf === "snoozed"}
				until={until}
				onSnooze={() => act("snooze")}
				onWake={() => act("wake")}
			/>
			<IconButton
				label="Settled"
				hint="Takes it off the list: you engaged with it, or chose not to."
				icon={<Check className="size-4" aria-hidden="true" />}
				size="sm"
				onClick={() => act("settle")}
			/>
		</>
	);
}

// Snooze until tomorrow on a card waiting in To review; Back to To review on one under Snoozed,
// its hint saying when the snooze would end.
//
//   until Thu 12:00 AM → "Snoozed until Thu 12:00 AM; puts it back in To review now."
function SnoozeOrWake({
	snoozed,
	until,
	onSnooze,
	onWake,
}: {
	snoozed: boolean;
	until: number | null;
	onSnooze: () => void;
	onWake: () => void;
}) {
	if (snoozed) {
		return (
			<IconButton
				label="Back to To review"
				hint={wakeHint(until)}
				icon={<Undo2 className="size-4" aria-hidden="true" />}
				size="sm"
				onClick={onWake}
			/>
		);
	}
	return (
		<IconButton
			label="Snooze until tomorrow"
			hint="Takes it off To review until tomorrow, when it is back on its own. Find it meanwhile under Snoozed."
			icon={<AlarmClock className="size-4" aria-hidden="true" />}
			size="sm"
			onClick={onSnooze}
		/>
	);
}

const snoozeEnd = new Intl.DateTimeFormat(undefined, {
	weekday: "short",
	hour: "numeric",
	minute: "2-digit",
});

// What waking does, with when the snooze would end; just what it does for one not snoozed.
function wakeHint(until: number | null): string {
	if (until === null) return "Puts it back in To review now.";
	return `Snoozed until ${snoozeEnd.format(until)}; puts it back in To review now.`;
}

// Opens the agent on a new chat with the proposal attached and a line naming it in the box, for
// the user to say what to change: "Let's revise the suggested comments on Jane Doe's post from
// Oct 9. ". Nothing for an activity Claude has proposed nothing for.
function Revise({ card }: { card: ActivityCard }) {
	const ask = useAgent();
	const { activity, proposal } = card;
	if (proposal === null) return null;
	const lead = activity.leadName ?? activity.leadUrl;
	return (
		<IconButton
			label="Revise with Xsocial"
			hint="Opens a chat with Xsocial about this suggestion, to rewrite its comments."
			icon={<AgentIcon />}
			size="sm"
			onClick={() =>
				ask({ draft: revisionDraft({ proposal, activity, lead }), proposalId: proposal.id })
			}
		/>
	);
}

// The lead whose post or comment it is, and when they wrote it. Also the head of a proposal's card
// in a chat with the agent (panel/agent/proposal.tsx).
//
//   (NA) Nervana Atef · posted 6 days ago
//
// One line, Linear-style: a small picture, the name in ink, then what they did and how long ago
// in grey, the full time in its tooltip; the name gives way first when the line is short. The
// lead's stage is a chip under it, with the importance and tags (@xsocial/ui's `Labels`).
//
// The name opens the lead's LinkedIn profile in the tab beside the panel (the host's `open`),
// which marks the tab first, so the load counts as Xsocial's visit against the day's limit,
// asking first once over it (docs/visits.md; the extension's opens.ts).
export function Lead({ activity }: { activity: Activity }) {
	const host = usePanelHost();
	const leadName = activity.leadName ?? activity.leadUrl;
	return (
		<div className="flex min-w-0 flex-1 items-center gap-2">
			<Avatar label={leadName} url={activity.leadPicture} size="sm" />
			<p className="flex min-w-0 items-baseline gap-1.5 text-body-sm">
				<button
					type="button"
					title="Open their LinkedIn profile"
					onClick={() => host.open(activity.leadUrl)}
					className="min-w-0 cursor-pointer truncate text-start text-label-sm text-ink hover:underline"
				>
					<bdi>{leadName}</bdi>
				</button>
				<Written activity={activity} />
			</p>
		</div>
	);
}

// What the lead did and when, after their name: "· posted 6 days ago", the full time on hover;
// "· commented" for an activity with no time.
function Written({ activity }: { activity: Activity }) {
	const verb = activity.kind === "post" ? "posted" : "commented";
	if (activity.occurredAt === null) return <span className="shrink-0 text-mute">· {verb}</span>;
	return (
		<time
			dateTime={new Date(activity.occurredAt).toISOString()}
			title={when.format(activity.occurredAt)}
			className="shrink-0 text-mute"
		>
			· {verb} {ago(activity.occurredAt, Date.now())}
		</time>
	);
}

// Opens `url` beside the panel (the host's `open`: the extension's tab, the window's in-app
// browser), so the panel stays open on it: here the post, its own `/posts/…` page, or for a
// comment or a repost the post it is on, never the feed (`postUrl`); a lead's profile beside the
// profile-views page (the extension's viewers.tsx).
export function Open({ url, label, hint }: { url: string; label: string; hint: string }) {
	const host = usePanelHost();
	return (
		<IconButton
			label={label}
			hint={hint}
			icon={<ArrowRight className="size-4" aria-hidden="true" />}
			size="sm"
			onClick={() => host.open(url)}
		/>
	);
}

// A warm lead's Connect (docs/warm.md, §8), ringed in the accent as what Xsocial suggests: their
// profile opened beside the panel, where the user connects, as Xsocial never does; nothing for a
// lead in any other stage.
function ConnectLink({ activity }: { activity: Activity }) {
	const host = usePanelHost();
	if (activity.leadStage !== "warm") return null;
	return (
		<IconButton
			label="Connect with them"
			hint="Warm: they answered you lately. Opens their profile beside the panel, where you connect."
			icon={<UserPlus className="size-4" aria-hidden="true" />}
			size="sm"
			tone="accent"
			onClick={() => host.open(activity.leadUrl)}
		/>
	);
}

// What the user reviews: the lead's post, or their comment under the post it is on.
export function Answered({ activity }: { activity: Activity }) {
	return (
		<div className="flex flex-col gap-2">
			<OnPost activity={activity} />
			<Text text={activity.text} />
		</div>
	);
}

// For a comment, the post it is on, quieter, so the lead's own words stand out below it.
function OnPost({ activity }: { activity: Activity }) {
	const target = activity.target;
	if (activity.kind !== "comment" || !target?.text) return null;
	return (
		<div className="border-hairline border-s-2 ps-3">
			<p className="text-body-sm text-mute">{onWhose(target.author)}</p>
			<Clamped text={target.text} lines={3} className="text-body-sm text-mute" />
		</div>
	);
}

// Whose post the comment is on: "On Acme's post:", or "On a post:" when its author is unknown.
function onWhose(author: string | null): string {
	if (author === null) return "On a post:";
	return `On ${author}'s post:`;
}

function Text({ text }: { text: string | null }) {
	if (!text) return null;
	return <Clamped text={text} lines={3} className="text-body-md text-ink" />;
}

// What the card says of the activity, as short as it can: the line Xsocial wrote on what it is
// about, with "Show post" folding out the post (or the comment, under the post it is on) beneath
// it; the post itself, as before, when Xsocial wrote no such line.
//
//   Jane shares that Acme raised a $10M Series A and is hiring three engineers.
//   Show post
function Gist({ activity }: { activity: Activity }) {
	const [open, setOpen] = useState(false);
	if (activity.summary === null) return <Answered activity={activity} />;
	return (
		<div className="flex flex-col gap-2">
			<p dir="auto" className="text-body-md text-ink">
				{activity.summary}
			</p>
			<button
				type="button"
				aria-expanded={open}
				onClick={() => setOpen(!open)}
				className="cursor-pointer self-start text-body-sm text-mute hover:text-ink"
			>
				{postToggle(open)}
			</button>
			<Folded open={open} activity={activity} />
		</div>
	);
}

// What the toggle under the summary says: "Show post" while the post is folded away.
function postToggle(open: boolean): string {
	if (open) return "Hide post";
	return "Show post";
}

// The post (or the comment) under its summary, once shown, set off by a hairline at its side.
function Folded({ open, activity }: { open: boolean; activity: Activity }) {
	if (!open) return null;
	return (
		<div className="border-hairline border-s-2 ps-3">
			<Answered activity={activity} />
		</div>
	);
}

// A section of the card below a hairline, titled like the window's.
function Section({ title, children }: { title: string; children: ReactNode }) {
	return (
		<section className="flex flex-col gap-2 border-hairline border-t pt-3">
			<h3 className="font-mono text-eyebrow text-mute uppercase">{title}</h3>
			{children}
		</section>
	);
}

/**
 * What Xsocial suggests, to compose what goes out and schedule it (compose.tsx), what it sends
 * shown queued at once (`queue`); nothing while it proposed nothing.
 */
function Suggested({
	card,
	schedule,
	queue,
}: {
	card: ActivityCard;
	schedule: ScheduleIt;
	queue: Queue;
}) {
	if (card.proposal === null) return null;
	return (
		<Section title="Xsocial suggests">
			<Compose card={card} schedule={schedule} queue={queue} />
		</Section>
	);
}

// One of Claude's comments, its reason under it, and a button to copy it: the agent's proposal
// card (agent/proposal.tsx) lists them so, to read rather than compose.
export function ChoiceItem({ choice }: { choice: Choice }) {
	return (
		<li className="flex items-start gap-2 rounded-sm border border-hairline p-3">
			<div className="flex min-w-0 flex-1 flex-col gap-1">
				<p dir="auto" className="whitespace-pre-line text-body-md text-ink">
					{choice.text}
				</p>
				<p dir="auto" className="flex items-center gap-2 text-body-sm text-mute">
					<Pick pick={choice.pick} />
					{choice.reason}
				</p>
			</div>
			<CopyButton text={choice.text} />
		</li>
	);
}

function Pick({ pick }: { pick: boolean }) {
	if (!pick) return null;
	return (
		<span className="shrink-0 rounded-full bg-link-soft px-2 font-mono text-eyebrow text-link-deep uppercase">
			My pick
		</span>
	);
}

/**
 * What the app will send for the activity through Publora, or failed to, then what the composer
 * just sent, queued, until the list is read again with it. One sent shows under Done on LinkedIn
 * instead, and a cancelled one never goes out, so both are left out.
 */
function Scheduled({ schedules, queued }: { schedules: Schedule[]; queued: Queued[] }) {
	const waiting = schedules.filter(
		(schedule) => schedule.status !== "done" && schedule.status !== "cancelled",
	);
	if (waiting.length === 0 && queued.length === 0) return null;
	return (
		<Section title="Scheduled">
			<ul className="flex flex-col gap-2">
				{waiting.map((schedule) => (
					<ScheduleItem key={schedule.id} schedule={schedule} />
				))}
				{queued.map((sent) => (
					<QueuedItems key={`queued-${sent.at}`} queued={sent} />
				))}
			</ul>
		</Section>
	);
}

/** What one send queued, a line per part. */
function QueuedItems({ queued }: { queued: Queued }) {
	return queued.parts.map((part) => (
		<QueuedItem key={part.part} part={part} sending={queued.sending} />
	));
}

/**
 * A part just sent, before the app answers with its schedule: what it sends, and "Queued" (or
 * "Sending now…"), without a time, which the app paces it at.
 *
 *   👍 Reacts with Like
 *      Queued
 */
function QueuedItem({ part, sending }: { part: PartSent; sending: boolean }) {
	return (
		<li className="flex items-start gap-2">
			<PartIcon of={part} />
			<div className="flex min-w-0 flex-1 flex-col gap-1">
				<Part of={part} reacted="Reacts with" reposted="Reposts it" />
				<span className="text-body-sm text-mute">{queuedStanding(sending)}</span>
			</div>
		</li>
	);
}

function ScheduleItem({ schedule }: { schedule: Schedule }) {
	return (
		<li className="flex items-start gap-2">
			<PartIcon of={schedule} />
			<div className="flex min-w-0 flex-1 flex-col gap-1">
				<Part of={schedule} reacted="Reacts with" reposted="Reposts it" />
				<Standing schedule={schedule} />
			</div>
		</li>
	);
}

// Where a schedule stands:
//
// | status    | reads                          |
// | --------- | ------------------------------ |
// | scheduled | "Due 14 Oct 2026, 11:20"       |
// | sending   | "Sending now…"                 |
// | failed    | "Failed: Publora is down"      |
function Standing({ schedule }: { schedule: Schedule }) {
	if (schedule.status === "failed") {
		return <span className="text-body-sm text-error">Failed: {schedule.error}</span>;
	}
	if (schedule.status === "sending") {
		return <span className="text-body-sm text-mute">Sending now…</span>;
	}
	return <span className="text-body-sm text-mute">Due {when.format(schedule.dueAt)}</span>;
}

// Who made an engagement, as its line says it: the app through Publora, or the user by hand, as
// something told the app.
const SOURCES: Record<EngagementSource, string> = {
	schedule: "by Xsocial",
	extension: "by you, seen by the extension",
	claude: "by you, as you told Xsocial",
	manual: "by you, recorded in Xsocial",
};

// What was done on LinkedIn on the activity, the earliest first, one line each, with what
// people did in answer to each of the user's comments under it (responses.tsx):
//
//   👍 Reacted with Like
//      by you, seen by the extension · 14 Oct 2026, 09:30
//   💬 Well said, Jane!
//      by you, seen by the extension · 14 Oct 2026, 09:32
//      │ 👍 Jane Doe liked it
//      │    Your lead · yesterday
//
// A reaction taken back since stays, struck through.
export function Engaged({
	engagements,
	responses,
}: {
	engagements: Engagement[];
	responses: Response[];
}) {
	if (engagements.length === 0) return null;
	return (
		<Section title="Done on LinkedIn">
			<ul className="flex flex-col gap-2">
				{engagements.map((engagement) => (
					<EngagementItem
						key={engagement.id}
						engagement={engagement}
						responses={responses.filter((response) => response.engagementId === engagement.id)}
					/>
				))}
			</ul>
		</Section>
	);
}

function EngagementItem({
	engagement,
	responses,
}: {
	engagement: Engagement;
	responses: Response[];
}) {
	const taken = engagement.undoneAt === null ? "" : "line-through opacity-60";
	return (
		<li className={`flex items-start gap-2 ${taken}`}>
			<PartIcon of={engagement} />
			<div className="flex min-w-0 flex-1 flex-col gap-1">
				<Part of={engagement} reacted="Reacted with" reposted="Reposted it" />
				<span className="text-body-sm text-mute">
					{SOURCES[engagement.source]} · {when.format(engagement.madeAt)}
				</span>
				<Responses responses={responses} />
			</div>
		</li>
	);
}

// A schedule or an engagement: what each is, tagged by its part.
/** Something a line describes by its part: a schedule, an engagement, or a part just queued. */
type Made = Schedule | Engagement | PartSent;

function PartIcon({ of }: { of: Made }) {
	const className = "mt-0.5 size-4 shrink-0 text-mute";
	if (of.part === "reaction") {
		const { Icon } = REACTION_LOOKS[of.reaction];
		return <Icon aria-hidden="true" className={className} />;
	}
	if (of.part === "repost") return <Repeat2 aria-hidden="true" className={className} />;
	return <MessageSquare aria-hidden="true" className={className} />;
}

// "Reacted with Like" (or "Reacts with Like"), the repost's words, or the comment's own words.
function Part({ of, reacted, reposted }: { of: Made; reacted: string; reposted: string }) {
	if (of.part === "reaction") {
		return (
			<span className="text-body-md text-ink">
				{reacted} {REACTION_LOOKS[of.reaction].label}
			</span>
		);
	}
	if (of.part === "repost") return <span className="text-body-md text-ink">{reposted}</span>;
	return <Clamped text={of.text} lines={3} className="text-body-md text-ink" />;
}
