import {
	type Activity,
	type ActivityCard,
	type Choice,
	type Engagement,
	type EngagementSource,
	postUrl,
	type Reaction,
	type Response,
	type Schedule,
} from "@xsocial/common";
import {
	AgentIcon,
	Avatar,
	Clamped,
	IconButton,
	Labels,
	Notice,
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
	Copy,
	MessageSquare,
	Repeat2,
	Trash2,
	Undo2,
} from "lucide-react";
import { type ReactNode, useState } from "react";

import type { Act, Acts, Shelf } from "@/panel/review/load";
import { Responses } from "@/panel/review/responses";
import { type Step, steps } from "@/panel/review/steps";

const when = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

// The words of the button that opens an activity's post (`Open`).
export const TO_POST = "Go to the post";
export const IN_THIS_TAB = "Opens it in this tab, beside the panel.";

// How long "Copied" shows on a copy button after it was pressed.
const COPIED_FOR = 2000;

type CardProps = {
	card: ActivityCard;
	// The shelf it is listed on, null for To review itself: under Snoozed, Back to To review
	// takes Snooze's place; under Archived, Unarchive and Delete take the place of the rest.
	shelf: Shelf | null;
	acts: Acts;
};

// One activity to review, as a to-do for the user on LinkedIn, read top to bottom:
//
//   (avatar) Jane Doe · Posted 12 Oct 2026, 09:14    [✦] [→] [🗄] [⏰] [✓]
//   [High] [Funding]: how much it matters and its tags, when it has any
//   what it is about, in a line or two, then "Show post", which folds out the post (or the
//   comment, under the post it is on); the post itself when Xsocial wrote no such line (`Gist`)
//   ─ why Xsocial suggests what it does, then the steps: react, repost, comment or reply, each
//     comment to copy, each step checked once done
//   ─ Scheduled: what the app will send for it
//   ─ Done on LinkedIn: what was done, by whom
//
// The icons open the agent on a new chat about the proposal, to revise it together (as the
// desktop window's "Revise with Xsocial" does), open the post in the tab beside the panel, then
// act on the activity as its shelf allows (`Actions`): archive, snooze and settle it.
export function Card({ card, shelf, acts }: CardProps) {
	const { activity } = card;
	const [error, setError] = useState<string | null>(null);
	const [busy, setBusy] = useState(false);

	// Does a button's act, holding the buttons still meanwhile and showing why it could not.
	async function run(act: Act) {
		setBusy(true);
		setError(await act(activity.id));
		setBusy(false);
	}

	return (
		<li className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-4">
			<div className="flex items-start gap-2">
				<Lead activity={activity} />
				<Revise card={card} />
				<Open url={postUrl(activity)} label={TO_POST} hint={IN_THIS_TAB} />
				<Actions
					shelf={shelf}
					until={activity.snoozedUntil}
					busy={busy}
					act={(name) => run(acts[name])}
				/>
			</div>
			<Labels importance={activity.importance} tags={activity.tags} />
			<Gist activity={activity} />
			<Suggested card={card} />
			<Scheduled schedules={card.schedules} />
			<Engaged engagements={card.engagements} responses={card.responses} />
			<Failure error={error} />
		</li>
	);
}

// The card's buttons acting on its activity, by the shelf it is on, each doing its act through
// `act` and held still while one goes (`busy`):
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
	busy,
	act,
}: {
	shelf: Shelf | null;
	until: number | null;
	busy: boolean;
	act: (name: keyof Acts) => void;
}) {
	if (shelf === "archived") {
		return (
			<>
				<IconButton
					label="Unarchive"
					hint="Puts it back in To review now."
					icon={<ArchiveRestore className="size-4" aria-hidden="true" />}
					tone="outline"
					disabled={busy}
					onClick={() => act("unarchive")}
				/>
				<IconButton
					label="Delete"
					hint="Deletes it for good: out of every list. A run never brings it back."
					icon={<Trash2 className="size-4" aria-hidden="true" />}
					tone="outline"
					disabled={busy}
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
				tone="outline"
				disabled={busy}
				onClick={() => act("archive")}
			/>
			<SnoozeOrWake
				snoozed={shelf === "snoozed"}
				until={until}
				busy={busy}
				onSnooze={() => act("snooze")}
				onWake={() => act("wake")}
			/>
			<IconButton
				label="Settled"
				hint="Takes it off the list: you engaged with it, or chose not to."
				icon={<Check className="size-4" aria-hidden="true" />}
				tone="outline"
				disabled={busy}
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
	busy,
	onSnooze,
	onWake,
}: {
	snoozed: boolean;
	until: number | null;
	busy: boolean;
	onSnooze: () => void;
	onWake: () => void;
}) {
	if (snoozed) {
		return (
			<IconButton
				label="Back to To review"
				hint={wakeHint(until)}
				icon={<Undo2 className="size-4" aria-hidden="true" />}
				tone="outline"
				disabled={busy}
				onClick={onWake}
			/>
		);
	}
	return (
		<IconButton
			label="Snooze until tomorrow"
			hint="Takes it off To review until tomorrow, when it is back on its own. Find it meanwhile under Snoozed."
			icon={<AlarmClock className="size-4" aria-hidden="true" />}
			tone="outline"
			disabled={busy}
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
			tone="outline"
			onClick={() =>
				ask({ draft: revisionDraft({ proposal, activity, lead }), proposalId: proposal.id })
			}
		/>
	);
}

// The lead whose post or comment it is, and when they wrote it. Also the head of a proposal's card
// in a chat with the agent (panel/agent/proposal.tsx).
export function Lead({ activity }: { activity: Activity }) {
	const name = activity.leadName ?? activity.leadUrl;
	return (
		<div className="flex min-w-0 flex-1 items-center gap-3">
			<Avatar label={name} url={activity.leadPicture} size="md" />
			<div className="min-w-0 flex-1">
				<p className="truncate text-label-sm text-ink">
					<bdi>{name}</bdi>
				</p>
				<Written activity={activity} />
			</div>
		</div>
	);
}

function Written({ activity }: { activity: Activity }) {
	const verb = activity.kind === "post" ? "Posted" : "Commented";
	if (activity.occurredAt === null) return <p className="text-body-sm text-mute">{verb}</p>;
	return (
		<p className="text-body-sm text-mute">
			{verb} {when.format(activity.occurredAt)}
		</p>
	);
}

// Opens `url` in the tab beside the panel, so the panel stays open on it: here the post, its own
// `/posts/…` page, or for a comment or a repost the post it is on, never the feed (`postUrl`);
// a lead's profile beside the profile-views page (viewers.tsx).
export function Open({ url, label, hint }: { url: string; label: string; hint: string }) {
	async function open() {
		const tab = (await chrome.tabs.query({ active: true, currentWindow: true })).at(0);
		if (tab?.id === undefined) {
			await chrome.tabs.create({ url });
			return;
		}
		await chrome.tabs.update(tab.id, { url });
	}
	return (
		<IconButton
			label={label}
			hint={hint}
			icon={<ArrowRight className="size-4" aria-hidden="true" />}
			tone="outline"
			onClick={open}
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
				className="cursor-pointer self-start text-body-sm text-link hover:text-link-deep"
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

// What Xsocial suggests, and why, as steps; nothing while it proposed nothing.
function Suggested({ card }: { card: ActivityCard }) {
	const todo = steps(card);
	if (todo.length === 0) return null;
	return (
		<Section title="Xsocial suggests">
			<Reason reason={card.proposal?.suggestion?.reason} />
			<ol className="flex flex-col gap-3">
				{todo.map((step) => (
					<StepItem key={step.kind} step={step} />
				))}
			</ol>
		</Section>
	);
}

// Why Xsocial suggests what it does, in a line.
function Reason({ reason }: { reason: string | undefined }) {
	if (!reason) return null;
	return (
		<p dir="auto" className="text-body-sm text-mute">
			{reason}
		</p>
	);
}

function StepItem({ step }: { step: Step }) {
	if (step.kind === "react") return <ReactStep reaction={step.reaction} done={step.done} />;
	if (step.kind === "repost") return <RepostStep done={step.done} />;
	return <CommentStep kind={step.kind} choices={step.choices} done={step.done} />;
}

function ReactStep({ reaction, done }: { reaction: Reaction; done: boolean }) {
	const { label, Icon } = REACTION_LOOKS[reaction];
	return (
		<li className="flex items-center gap-2 text-label-sm text-ink">
			<Icon className="size-4 text-link" aria-hidden="true" />
			React with {label}
			<DoneMark done={done} />
		</li>
	);
}

function RepostStep({ done }: { done: boolean }) {
	return (
		<li className="flex items-center gap-2 text-label-sm text-ink">
			<Repeat2 className="size-4 text-link" aria-hidden="true" />
			Repost it
			<DoneMark done={done} />
		</li>
	);
}

// The comment to write, or the reply: Claude's choices, each to copy and paste on LinkedIn.
function CommentStep({
	kind,
	choices,
	done,
}: {
	kind: "comment" | "reply";
	choices: Choice[];
	done: boolean;
}) {
	const title = kind === "comment" ? "Comment with one of these" : "Reply with one of these";
	return (
		<li className="flex flex-col gap-2">
			<p className="flex items-center gap-2 text-label-sm text-ink">
				<MessageSquare className="size-4 text-link" aria-hidden="true" />
				{title}
				<DoneMark done={done} />
			</p>
			<ul className="flex flex-col gap-2">
				{choices.map((choice) => (
					<ChoiceItem key={choice.id} choice={choice} />
				))}
			</ul>
		</li>
	);
}

// One of Claude's comments, its reason under it, and a button to copy it.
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

// Copies a comment to paste on LinkedIn; a check for a moment once it is copied.
function CopyButton({ text }: { text: string }) {
	const [copied, setCopied] = useState(false);
	async function copy() {
		await navigator.clipboard.writeText(text);
		setCopied(true);
		setTimeout(() => setCopied(false), COPIED_FOR);
	}
	return (
		<IconButton
			label={copied ? "Copied" : "Copy"}
			icon={<CopyIcon copied={copied} />}
			tone="outline"
			onClick={copy}
		/>
	);
}

function CopyIcon({ copied }: { copied: boolean }) {
	if (copied) return <Check className="size-4" aria-hidden="true" />;
	return <Copy className="size-4" aria-hidden="true" />;
}

// A check after a step an engagement shows done.
function DoneMark({ done }: { done: boolean }) {
	if (!done) return null;
	return (
		<span className="flex items-center gap-1 text-body-sm text-link">
			<Check className="size-4" aria-hidden="true" />
			Done
		</span>
	);
}

// What the app will send for the activity through Publora, or failed to. One sent shows under
// Done on LinkedIn instead, and a cancelled one never goes out, so both are left out.
function Scheduled({ schedules }: { schedules: Schedule[] }) {
	const waiting = schedules.filter(
		(schedule) => schedule.status !== "done" && schedule.status !== "cancelled",
	);
	if (waiting.length === 0) return null;
	return (
		<Section title="Scheduled">
			<ul className="flex flex-col gap-2">
				{waiting.map((schedule) => (
					<ScheduleItem key={schedule.id} schedule={schedule} />
				))}
			</ul>
		</Section>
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
type Made = Schedule | Engagement;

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

function Failure({ error }: { error: string | null }) {
	if (!error) return null;
	return (
		<Notice tone="warning" title="Could not settle it">
			{error}
		</Notice>
	);
}
