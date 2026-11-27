import {
	type ConnectionState,
	type Lead,
	type LeadStage,
	type Mark,
	type MemberConnection,
	safe,
} from "@xsocial/common";
import {
	IconButton,
	Skeleton,
	STAGE_NAMES,
	STAGE_RECOMMENDATIONS,
	StageIcon,
	toast,
} from "@xsocial/ui";
import {
	ArrowRight,
	BadgeCheck,
	Handshake,
	MessageCircleQuestion,
	MessageSquareCheck,
} from "lucide-react";
import {
	type ReactNode,
	startTransition,
	useCallback,
	useEffect,
	useOptimistic,
	useState,
} from "react";

import { sortBy } from "remeda";

import { usePanelHost } from "@/panel/views/host";

/** Writes a day as the section says it: "Nov 24". */
const shortDayFormatter = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });

/** Each connection state, said in a line. */
const CONNECTION_TEXTS: Record<ConnectionState, string> = {
	connected: "1st degree",
	invited: "Invitation pending",
	"not-connected": "Not connected",
};

/** Each mark's toggle: its label (its tooltip's) and its icon. */
const MARK_TOGGLES: Record<Mark, { label: string; icon: ReactNode }> = {
	messaged: {
		label: "I sent them the first message",
		icon: <MessageSquareCheck aria-hidden="true" />,
	},
	converted: { label: "They became a customer", icon: <BadgeCheck aria-hidden="true" /> },
};

/**
 * A lead's stage (docs/warm.md, §8), under their card beside their profile (standing.tsx), as
 * Linear's properties: a row each for the stage and since when, why, what Xsocial recommends, and
 * each member's connection with the lead, as their profile last showed it; at the title's end,
 * the two marks only the user can set, toggled at once. Xsocial never clicks Connect or sends a
 * message: the member does, and says so with the marks. Read again whenever the panel may be
 * stale.
 *
 *   Stage                                       (✉✓) (✪)
 *   Stage    ◑ Invited · since Nov 27
 *   Why      ? Invited today
 *   Next     → Keep engaging lightly; withdraw the
 *              invitation after 30 days
 *   Owner    🤝 Invitation pending · Nov 27
 */
export function LeadStageSection({ lead }: { lead: Lead }) {
	const leadStage = useLeadStage(lead);
	return (
		<section aria-label="Their stage" className="flex flex-col gap-1">
			<header className="flex h-7 items-center gap-1">
				<h2 className="me-auto text-label-sm text-ink">Stage</h2>
				<MarkToggles lead={lead} leadStage={leadStage.answer} reload={leadStage.reload} />
			</header>
			<StageFields lead={lead} leadStage={leadStage.answer} />
		</section>
	);
}

/**
 * The lead's stage as last read, and reading it again: at first, whenever the panel may be stale
 * (`onChanged`), and after each mark. Null until the first answer; a failure toasts, keeping the
 * last answer.
 */
function useLeadStage(lead: Lead): { answer: LeadStage | null; reload: () => Promise<void> } {
	const host = usePanelHost();
	const [answer, setAnswer] = useState<LeadStage | null>(null);

	const reload = useCallback(async () => {
		const read = await safe(host.client().leadStage(lead.id));
		if (read.errored()) return toast(read.error().message);
		setAnswer(read.unwrap());
	}, [host, lead.id]);

	useEffect(() => {
		void reload();
		return host.onChanged(() => void reload());
	}, [host, reload]);

	return { answer, reload };
}

/** The two marks' toggles; nothing until the stage is read. */
function MarkToggles({
	lead,
	leadStage,
	reload,
}: {
	lead: Lead;
	leadStage: LeadStage | null;
	reload: () => Promise<void>;
}) {
	if (leadStage === null) return null;
	return (
		<>
			<MarkToggle mark="messaged" lead={lead} leadStage={leadStage} reload={reload} />
			<MarkToggle mark="converted" lead={lead} leadStage={leadStage} reload={reload} />
		</>
	);
}

/**
 * One mark, a toggle icon button ringed in the accent blue while set (`IconButton`'s accent, for
 * what is done), the plain icon while not. Optimistic: it turns at once and holds until the stage
 * reads again; a refusal toasts, and the read puts it back.
 */
function MarkToggle({
	mark,
	lead,
	leadStage,
	reload,
}: {
	mark: Mark;
	lead: Lead;
	leadStage: LeadStage;
	reload: () => Promise<void>;
}) {
	const host = usePanelHost();
	const isSaved = leadStage.marks.some((leadMark) => leadMark.mark === mark);
	const [isMarked, showMarked] = useOptimistic(isSaved);

	/** Shows the mark turned at once, sets or clears it, then holds until the stage reads again. */
	function toggleMark() {
		const isMarkedNow = !isMarked;
		startTransition(async () => {
			showMarked(isMarkedNow);
			const saved = await safe(saveMark({ lead, mark, isMarked: isMarkedNow }));
			if (saved.errored()) toast(saved.error().message);
			await reload();
		});
	}

	/** Sets `mark` on the lead, or takes it back when `isMarked` is false. */
	function saveMark(change: { lead: Lead; mark: Mark; isMarked: boolean }) {
		if (change.isMarked) return host.client().setLeadMark(change.lead.id, change.mark);
		return host.client().clearLeadMark(change.lead.id, change.mark);
	}

	return (
		<IconButton
			aria-pressed={isMarked}
			label={MARK_TOGGLES[mark].label}
			size="sm"
			tone={chooseMarkTone(isMarked)}
			icon={MARK_TOGGLES[mark].icon}
			onClick={toggleMark}
		/>
	);
}

/** Chooses a mark's tone: the accent while it is set, the plain icon while not. */
function chooseMarkTone(isMarked: boolean): "accent" | "ghost" {
	if (isMarked) return "accent";
	return "ghost";
}

/**
 * The stage's fields once read, one a row, as Linear's properties: the stage, why, what to do
 * next, then each member's connection; their rows' shape until then.
 */
function StageFields({ lead, leadStage }: { lead: Lead; leadStage: LeadStage | null }) {
	if (leadStage === null) {
		return (
			<div className="flex flex-col gap-2 py-1">
				<span className="sr-only">Reading their stage</span>
				<Skeleton className="h-4 w-40" />
				<Skeleton className="h-4 w-full" />
				<Skeleton className="h-4 w-48" />
			</div>
		);
	}
	return (
		<dl className="flex flex-col">
			<StageField name="Stage" icon={<StageIcon stage={leadStage.stage} />}>
				{STAGE_NAMES[leadStage.stage]}
				<span className="text-mute"> · since {shortDayFormatter.format(leadStage.since)}</span>
			</StageField>
			<StageField name="Why" icon={<MessageCircleQuestion aria-hidden="true" />}>
				{leadStage.line}
			</StageField>
			<StageField name="Next" icon={<ArrowRight aria-hidden="true" />}>
				{STAGE_RECOMMENDATIONS[leadStage.stage]}
			</StageField>
			<Connections lead={lead} connections={leadStage.connections} />
		</dl>
	);
}

/**
 * One row of the stage's fields: its name in a grey column of its own, so the values line up,
 * then the value's icon, each in one column too, and its words, wrapping under themselves.
 *
 *   Stage   ◑ Invited · since Nov 27
 *   Next    → Keep engaging lightly; withdraw the
 *             invitation after 30 days
 */
function StageField({
	name,
	icon,
	children,
}: {
	name: string;
	icon: ReactNode;
	children: ReactNode;
}) {
	return (
		<div className="grid grid-cols-[5rem_minmax(0,1fr)] py-1 text-body-sm leading-5">
			<dt className="text-mute">{name}</dt>
			<dd className="flex min-w-0 gap-2 text-ink">
				<span className="flex h-5 w-3.5 shrink-0 items-center justify-center text-mute [&_svg]:size-3.5">
					{icon}
				</span>
				<span className="min-w-0">{children}</span>
			</dd>
		</div>
	);
}

/**
 * Each member's connection with the lead, as their profile last showed it, a row each named by
 * who they are to the lead: the owner's first, whose stage it is, then the teammates'; a row
 * saying none was read yet.
 */
function Connections({ lead, connections }: { lead: Lead; connections: MemberConnection[] }) {
	const icon = <Handshake aria-hidden="true" />;
	if (connections.length === 0) {
		return (
			<StageField name="Connection" icon={icon}>
				<span className="text-mute">Not read yet</span>
			</StageField>
		);
	}
	// The owner's first: the stage is theirs.
	const ownerFirst = sortBy(connections, (connection) => connection.memberId !== lead.ownerId);
	return (
		<>
			{ownerFirst.map((connection) => (
				<StageField
					key={connection.memberId}
					name={nameConnectionMember(lead, connection)}
					icon={icon}
				>
					{CONNECTION_TEXTS[connection.state]}
					<span className="text-mute"> · {shortDayFormatter.format(connection.seenAt)}</span>
				</StageField>
			))}
		</>
	);
}

/** Names a connection's member by what they are to the lead: its owner, or a teammate. */
function nameConnectionMember(lead: Lead, connection: MemberConnection): string {
	if (connection.memberId === lead.ownerId) return "Owner";
	return "Teammate";
}
