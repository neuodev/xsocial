import type { EngagementPart } from "@xsocial/common";
import { Avatar, Checkbox, ModeButton, Skeleton, Switch } from "@xsocial/ui";
import { Heart, MessageSquare, Repeat2 } from "lucide-react";
import { type ReactNode, startTransition, useOptimistic } from "react";

import {
	type Advocate,
	api,
	type BoostChoice,
	type Channel,
	type Publication,
	type PubloraAccount,
	toastFailure,
} from "@/api";
import {
	applyBoostChangeToLoaded,
	BOOST_TOPICS,
	findAccountPicture,
	listLoaded,
	PUBLORA_ACCOUNT_TOPICS,
} from "@/components/content/drafts/boost";
import {
	findAdvocateAccount,
	isSkipped,
	listBoostingAdvocates,
	listCommittedParts,
	listKeptParts,
	nameAdvocate,
	summarizeBoost,
	toggleAdvocate,
	toggleSkip,
} from "@/components/content/drafts/boosting";
import { useCommand } from "@/hooks/command";

/**
 * A draft's Boost property (docs/advocacy.md, §4 and §8), last in its properties: whether its
 * advocates engage on its LinkedIn posts once it goes out, and which of their parts it leaves out,
 * for this post only. Chosen before scheduling or after (the app cancels or plans what is planned
 * then); each change shows at once (boosting.ts), held until the boost loads again, a refusal a
 * toast. Shown whenever a LinkedIn channel is picked, saying why when nothing can be chosen: the
 * draft not made yet, no advocate, the boost not loaded. A paused advocate shows greyed.
 *
 *   Boost                                  (   ●)
 *   2 advocates · 2 likes · 1 repost
 *   ☑ (SA) Sara Ali                  [♡] [↻]
 *   ⊟ (TR) Tom Reed                  [♡]  ↻
 *     (JM) Jane Mock                 Paused
 */
export function BoostProperty({
	publication,
	channels,
	picked,
}: {
	/** The draft as saved; none before it is made. */
	publication: Publication | null;
	/** The org's channels, and those the draft goes out on, by `platformId`. */
	channels: Channel[];
	picked: string[];
}) {
	if (!isLinkedinPicked({ channels, picked })) return null;
	if (publication === null) {
		return <BoostNote says="Its advocates are chosen once the draft is saved." />;
	}
	return <BoostChooser publication={publication.id} />;
}

/** The property with only a line saying why nothing can be chosen yet. */
function BoostNote({ says }: { says: string }) {
	return (
		<section aria-label="Boost" className="flex flex-col gap-1.5">
			<h3 className="px-2 text-body-sm text-mute">Boost</h3>
			<p className="px-2 text-body-sm text-faint">{says}</p>
		</section>
	);
}

/** Whether any channel picked is a LinkedIn one: the only platform a boost engages on. */
function isLinkedinPicked({
	channels,
	picked,
}: {
	channels: Channel[];
	picked: string[];
}): boolean {
	return channels.some(
		(channel) => channel.platform === "linkedin" && picked.includes(channel.platformId),
	);
}

/** One change to the boost's choice, shown at once and saved. */
type Choose = (choice: BoostChoice) => void;

/** What an advocate's name is found by: the advocates, and the accounts they engage as. */
type AdvocateNames = { advocates: Advocate[]; accounts: PubloraAccount[] };

/** The property for the saved draft `publication`: its switch, its summary, its advocates. */
function BoostChooser({ publication }: { publication: string }) {
	const [loadedBoost, reloadBoost] = useCommand(
		() => api.publicationBoost(publication),
		publication,
		{ topics: BOOST_TOPICS, quiet: true },
	);
	const [advocates] = useCommand(api.advocates, "", { topics: ["advocates"], quiet: true });
	const [accounts] = useCommand(() => api.publoraAccounts({ platform: "linkedin" }), "linkedin", {
		topics: PUBLORA_ACCOUNT_TOPICS,
		quiet: true,
	});
	const [boost, showBoostChange] = useOptimistic(loadedBoost, applyBoostChangeToLoaded);

	/** Shows `choice` at once, saves it (a refusal a toast), then holds until the reload. */
	function choose(choice: BoostChoice) {
		startTransition(async () => {
			showBoostChange({ kind: "chosen", choice });
			await toastFailure(api.setPublicationBoost({ publication, choice }));
			await reloadBoost();
		});
	}

	if (boost.state === "loading" || advocates.state === "loading") {
		return <Skeleton className="h-8 w-full" label="Loading the boost" />;
	}
	if (boost.state === "failed" || advocates.state === "failed") {
		return <BoostNote says="The boost couldn't be loaded." />;
	}
	if (advocates.data.length === 0) {
		return <BoostNote says="No advocates yet: choose them in Settings → Advocates." />;
	}
	const choice: BoostChoice = { boosted: boost.data.boosted, skips: boost.data.skips };
	return (
		<section aria-label="Boost" className="flex flex-col gap-1.5">
			<div className="flex items-center justify-between px-2">
				<h3 className="text-body-sm text-mute">Boost</h3>
				<Switch
					checked={choice.boosted}
					onChange={(boosted) => choose({ ...choice, boosted })}
					label="Boost this post"
				/>
			</div>
			<p className="px-2 text-body-md text-ink">
				{summarizeBoost({ choice, advocates: advocates.data })}
			</p>
			<ChosenAdvocates
				choice={choice}
				advocateNames={{ advocates: advocates.data, accounts: listLoaded(accounts) }}
				choose={choose}
			/>
		</section>
	);
}

/**
 * The advocates, a row each, while the post is boosted (none once it is turned off): those
 * boosting first, then the paused, greyed, which no post is planned for until they are back.
 */
function ChosenAdvocates({
	choice,
	advocateNames,
	choose,
}: {
	choice: BoostChoice;
	advocateNames: AdvocateNames;
	choose: Choose;
}) {
	if (!choice.boosted) return null;
	const boostingAdvocates = listBoostingAdvocates(advocateNames.advocates);
	const pausedAdvocates = advocateNames.advocates.filter(
		(advocate) => !boostingAdvocates.includes(advocate),
	);
	return (
		<ul className="flex flex-col">
			{boostingAdvocates.map((advocate) => (
				<AdvocateRow
					key={advocate.id}
					advocate={advocate}
					advocateNames={advocateNames}
					choice={choice}
					choose={choose}
				/>
			))}
			{pausedAdvocates.map((advocate) => (
				<PausedAdvocateRow key={advocate.id} advocate={advocate} advocateNames={advocateNames} />
			))}
		</ul>
	);
}

/** A paused advocate: greyed, saying so, with nothing to choose (Settings → Advocates brings them back). */
function PausedAdvocateRow({
	advocate,
	advocateNames,
}: {
	advocate: Advocate;
	advocateNames: AdvocateNames;
}) {
	const account = findAdvocateAccount({ advocateId: advocate.id, ...advocateNames });
	const advocateName = nameAdvocate(account);
	return (
		<li className="flex h-8 items-center gap-2 px-2 opacity-60">
			<span className="size-3.5 shrink-0" />
			<Avatar label={advocateName} url={findAccountPicture(account)} size="sm" />
			<bdi className="min-w-0 flex-1 truncate text-body-md text-mute">{advocateName}</bdi>
			<span className="shrink-0 text-body-sm text-faint">Paused</span>
		</li>
	);
}

/**
 * One advocate: a box ticked while all their parts go out on this post (dashed for some), their
 * picture and name, and a toggle per part they commit to, pressed while it goes out.
 */
function AdvocateRow({
	advocate,
	advocateNames,
	choice,
	choose,
}: {
	advocate: Advocate;
	/** The advocates and their accounts, which the advocate's name is found by. */
	advocateNames: AdvocateNames;
	choice: BoostChoice;
	choose: Choose;
}) {
	const account = findAdvocateAccount({ advocateId: advocate.id, ...advocateNames });
	const advocateName = nameAdvocate(account);
	const committedParts = listCommittedParts(advocate);
	const keptCount = listKeptParts(choice, advocate).length;
	return (
		<li className="flex h-8 items-center gap-2 px-2">
			<Checkbox
				checked={keptCount === committedParts.length}
				partly={keptCount > 0 && keptCount < committedParts.length}
				onChange={() => choose(toggleAdvocate(choice, advocate))}
				label={`Boost with ${advocateName}`}
			/>
			<Avatar label={advocateName} url={findAccountPicture(account)} size="sm" />
			<bdi className="min-w-0 flex-1 truncate text-body-md text-ink">{advocateName}</bdi>
			{committedParts.map((part) => (
				<PartToggle
					key={part}
					skip={{ advocateId: advocate.id, part }}
					choice={choice}
					choose={choose}
				/>
			))}
		</li>
	);
}

/** Each part's toggle: its icon, and its name for screen readers and its tooltip. */
const PART_LOOKS: Record<EngagementPart, { icon: ReactNode; name: string }> = {
	reaction: { icon: <Heart aria-hidden="true" />, name: "Like" },
	repost: { icon: <Repeat2 aria-hidden="true" />, name: "Repost" },
	comment: { icon: <MessageSquare aria-hidden="true" />, name: "Comment" },
};

/** One part of one advocate's, pressed while it goes out on this post; pressed, left out or back. */
function PartToggle({
	skip,
	choice,
	choose,
}: {
	/** The advocate and part it toggles. */
	skip: { advocateId: Advocate["id"]; part: EngagementPart };
	choice: BoostChoice;
	choose: Choose;
}) {
	const partLook = PART_LOOKS[skip.part];
	const isKept = !isSkipped(choice.skips, skip);
	return (
		<ModeButton
			label={partLook.name}
			hint={describePartToggle(isKept)}
			icon={partLook.icon}
			active={isKept}
			onClick={() => choose(toggleSkip(choice, skip))}
		/>
	);
}

/** A part toggle's hint: what pressing it does. */
function describePartToggle(isKept: boolean): string {
	if (isKept) return "Goes out on this post. Press to leave it out.";
	return "Left out of this post. Press to take it back.";
}
