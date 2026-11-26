import type {
	ConnectionState,
	LeadId,
	LeadStage,
	Mark,
	MemberConnection,
	StageChange,
	UserId,
} from "@xsocial/common";
import { IconButton, Skeleton, STAGE_NAMES, STAGE_RECOMMENDATIONS, StageIcon } from "@xsocial/ui";
import {
	ArrowRight,
	BadgeCheck,
	CircleAlert,
	Handshake,
	History,
	MessageCircleQuestion,
	MessageSquareCheck,
} from "lucide-react";
import type { ReactNode } from "react";

import { api, type Member } from "@/api";
import type { Topic } from "@/changes";
import { Notes } from "@/components/analytics/section";
import { Card, Field, FieldText } from "@/components/issues/sidebar";
import { useDirectory } from "@/components/org/directory";
import { shortDate } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";
import { useSaved } from "@/hooks/optimistic/saved";

/** What a lead's stage holds, as topics: the API says "leads" whenever a stage moves. */
const STAGE_TOPICS: readonly Topic[] = ["leads"];

/** What the Stage card's (i) says: how a stage is decided, and that Xsocial never acts. */
const STAGE_NOTES = [
	"A lead's stage is its owner's: what you did on their posts, what they did back (a reply, a reaction to your comment, a view of your profile), and how you're connected on LinkedIn, as their profile last showed it in Chrome.",
	"Warm means they answered lately: a reply and one more signal, or a signal after three of your comments, within the org's window (Settings → Org → Stages).",
	"Xsocial only recommends: you connect and send the messages yourself, and say so with the marks.",
];

/** Each connection state, said in a field. */
const CONNECTION_TEXTS: Record<ConnectionState, string> = {
	connected: "1st degree",
	invited: "Invitation pending",
	"not-connected": "Not connected",
};

/** Each mark's toggle: its label (the tooltip's) and its icon. */
const MARK_TOGGLES: Record<Mark, { label: string; icon: ReactNode }> = {
	messaged: {
		label: "I sent them the first message",
		icon: <MessageSquareCheck aria-hidden="true" />,
	},
	converted: { label: "They became a customer", icon: <BadgeCheck aria-hidden="true" /> },
};

/**
 * A lead's stage (docs/warm.md, §8), a card of the profile's sidebar as Linear's issue page has
 * them (issues/sidebar.tsx): its marks, toggles at the title's end, and its (i); then the stage,
 * its icon and name, and since when; why, in one line; what Xsocial recommends; each member's
 * connection with the lead, as its profile last showed it; and its moves between stages. Read
 * again whenever a stage moves.
 *
 *   ┌ Stage                     (✉✓) (✪) (i) ┐
 *   │ Stage      • Warm  since Nov 20        │
 *   │ Why        Replied once and reacted…   │
 *   │ Next       Connect with them now       │
 *   │ Jane Doe   Invitation pending · Nov 24 │
 *   │ History    New Oct 3 · Warm Nov 20     │
 *   └────────────────────────────────────────┘
 */
export function StageCard({ leadId }: { leadId: LeadId }) {
	const [leadStage, reload] = useCommand(() => api.readLeadStage(leadId), leadId, {
		topics: STAGE_TOPICS,
	});
	return (
		<Card
			title="Stage"
			actions={<StageActions leadStage={leadStage} leadId={leadId} reload={reload} />}
		>
			<StageFields leadStage={leadStage} />
		</Card>
	);
}

/** The card's actions: the two marks once the stage loads, then the (i). */
function StageActions({
	leadStage,
	leadId,
	reload,
}: {
	leadStage: Loaded<LeadStage>;
	leadId: LeadId;
	/** Reads the stage again, settling once it has: what a mark holds out for. */
	reload: () => Promise<void>;
}) {
	return (
		<>
			<MarkToggles leadStage={leadStage} leadId={leadId} reload={reload} />
			<Notes notes={STAGE_NOTES} />
		</>
	);
}

/** The two marks' toggles; nothing until the stage loads. */
function MarkToggles({
	leadStage,
	leadId,
	reload,
}: {
	leadStage: Loaded<LeadStage>;
	leadId: LeadId;
	reload: () => Promise<void>;
}) {
	if (leadStage.state !== "ready") return null;
	return (
		<>
			<MarkToggle mark="messaged" leadStage={leadStage.data} leadId={leadId} reload={reload} />
			<MarkToggle mark="converted" leadStage={leadStage.data} leadId={leadId} reload={reload} />
		</>
	);
}

/**
 * One mark only the user sets on the lead, a toggle icon button: ringed in the accent blue while
 * set, as `IconButton`'s accent tone marks what is already done; the plain icon while not.
 * Optimistic (hooks/optimistic/saved.ts): it turns at once, held until the stage reads itself
 * again; a refusal toasts, and the reload puts it back.
 */
function MarkToggle({
	mark,
	leadStage,
	leadId,
	reload,
}: {
	mark: Mark;
	leadStage: LeadStage;
	leadId: LeadId;
	reload: () => Promise<void>;
}) {
	const [isMarked, setMarked] = useSaved({
		saved: leadStage.marks.some((leadMark) => leadMark.mark === mark),
		save: (isMarkedNow: boolean) => saveMark({ leadId, mark, isMarked: isMarkedNow }),
		reload,
	});
	return (
		<IconButton
			aria-pressed={isMarked}
			label={MARK_TOGGLES[mark].label}
			size="sm"
			tone={chooseMarkTone(isMarked)}
			icon={MARK_TOGGLES[mark].icon}
			onClick={() => setMarked(!isMarked)}
		/>
	);
}

/** Chooses a mark's tone: the accent while it is set, the plain icon while not. */
function chooseMarkTone(isMarked: boolean): "accent" | "ghost" {
	if (isMarked) return "accent";
	return "ghost";
}

/** Sets `mark` on the lead, or takes it back when `isMarked` is false. */
function saveMark({ leadId, mark, isMarked }: { leadId: LeadId; mark: Mark; isMarked: boolean }) {
	if (isMarked) return api.setLeadMarks([leadId], mark);
	return api.clearLeadMarks([leadId], mark);
}

/** The card's fields once the stage loads; their shape while loading; a line when it failed. */
function StageFields({ leadStage }: { leadStage: Loaded<LeadStage> }) {
	if (leadStage.state === "loading") return <StageSkeleton />;
	if (leadStage.state === "failed") {
		return (
			<Field name="Stage">
				<FieldText icon={<CircleAlert aria-hidden="true" />}>Can't be read now</FieldText>
			</Field>
		);
	}
	return (
		<>
			<Field name="Stage">
				<FieldText icon={<StageIcon stage={leadStage.data.stage} />}>
					{STAGE_NAMES[leadStage.data.stage]}
					<span className="text-mute"> since {shortDate(leadStage.data.since)}</span>
				</FieldText>
			</Field>
			<Field name="Why" align="top">
				<FieldText icon={<MessageCircleQuestion aria-hidden="true" />} wrap>
					{leadStage.data.line}
				</FieldText>
			</Field>
			<Field name="Next" align="top">
				<FieldText icon={<ArrowRight aria-hidden="true" />} wrap>
					{STAGE_RECOMMENDATIONS[leadStage.data.stage]}
				</FieldText>
			</Field>
			<Connections connections={leadStage.data.connections} />
			<Field name="History" align="top">
				<FieldText icon={<History aria-hidden="true" />} wrap>
					<StageMoves history={leadStage.data.history} />
				</FieldText>
			</Field>
		</>
	);
}

/**
 * Each member's connection with the lead, a field each named by the member, as the extension
 * last read it on the lead's profile; a field saying none was read yet.
 */
function Connections({ connections }: { connections: MemberConnection[] }) {
	const members = useDirectory();
	if (connections.length === 0) {
		return (
			<Field name="Connected">
				<FieldText icon={<Handshake aria-hidden="true" />}>Not read yet</FieldText>
			</Field>
		);
	}
	return (
		<>
			{connections.map((connection) => (
				<Connection key={connection.memberId} connection={connection} members={members} />
			))}
		</>
	);
}

/** One member's connection: their name, then the state and when it was last read. */
function Connection({ connection, members }: { connection: MemberConnection; members: Member[] }) {
	return (
		<Field name={nameMember(connection.memberId, members)}>
			<FieldText icon={<Handshake aria-hidden="true" />}>
				{CONNECTION_TEXTS[connection.state]}
				<span className="text-mute"> · {shortDate(connection.seenAt)}</span>
			</FieldText>
		</Field>
	);
}

/** Names a member by their id among the org's members: "Omar Kamal"; "A former member" else. */
function nameMember(memberId: UserId, members: Member[]): string {
	const member = members.find((orgMember) => orgMember.userId === memberId);
	if (member === undefined) return "A former member";
	return member.name;
}

/**
 * The lead's moves between stages, oldest first, each the stage it entered and when, running on
 * as words do: "New Oct 3 · Warming Oct 10 · Warm Nov 20".
 */
function StageMoves({ history }: { history: StageChange[] }) {
	return (
		<>
			{history.map((change, place) => (
				<StageMove
					key={`${change.changedAt}-${change.toStage}`}
					change={change}
					isFirst={place === 0}
				/>
			))}
		</>
	);
}

/**
 * One move: a dot after the move before it, then the stage entered and its day in grey, kept on
 * one line. The dot's spaces stay outside it, so the history breaks between moves, never inside
 * one: "New 26 Nov · Converted 26 Nov ·" then "New 26 Nov" on the next line.
 */
function StageMove({ change, isFirst }: { change: StageChange; isFirst: boolean }) {
	return (
		<>
			<MoveSeparator isFirst={isFirst} />
			<span className="whitespace-nowrap">
				{STAGE_NAMES[change.toStage]}{" "}
				<span className="text-mute">{shortDate(change.changedAt)}</span>
			</span>
		</>
	);
}

/** The " · " before a move; nothing before the first. */
function MoveSeparator({ isFirst }: { isFirst: boolean }) {
	if (isFirst) return null;
	return <span className="text-mute"> · </span>;
}

/** In the shape of what comes: the stage's field and the reason's, as a field's rows are. */
function StageSkeleton() {
	return (
		<div className="flex flex-col">
			<span className="sr-only">Loading their stage</span>
			<Field name="Stage">
				<Skeleton className="mx-2 h-4 w-32" />
			</Field>
			<Field name="Why">
				<Skeleton className="mx-2 h-4 w-full" />
			</Field>
		</div>
	);
}
