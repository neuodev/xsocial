import { Avatar, IconButton, Skeleton } from "@xsocial/ui";
import { cva } from "class-variance-authority";
import { RotateCw, X } from "lucide-react";
import { startTransition, useOptimistic } from "react";

import {
	type Advocate,
	api,
	type Boost,
	type BoostPart,
	type Channel,
	type PubloraAccount,
	toastFailure,
} from "@/api";
import type { Topic } from "@/changes";
import {
	applyBoostChange,
	type BoostChange,
	describePartStanding,
	findAdvocateAccount,
	isPendingPart,
	labelPart,
	nameAdvocate,
} from "@/components/content/drafts/boosting";
import { nameOf } from "@/components/content/drafts/results";
import { plural } from "@/format";
import { type Loaded, useCommand } from "@/hooks/command";

/**
 * What a publication's boost changes with: "publications" and "schedules", which its choice, its
 * comments written or approved and the publication sent or taken back name; "schedules" alone, a
 * part taken off, tried again, or sent by the publisher.
 */
export const BOOST_TOPICS: readonly Topic[] = ["publications", "schedules"];

/**
 * What the org's Publora accounts, which name each advocate, change with: "settings", their keys
 * synced and owners set (under `publora/`); "channels", a channel's owner, which is its account's.
 */
export const PUBLORA_ACCOUNT_TOPICS: readonly Topic[] = ["settings", "channels"];

/**
 * A publication's Boost section (docs/advocacy.md, §4 and §8), under its post: its advocates'
 * likes, reposts and comments on each of its LinkedIn posts, a row each, with where it stands; a
 * waiting one taken off this post (✕), a failed one tried again (↻). Each change shows at once
 * (boosting.ts), held until the boost loads again; a refusal toasts and the reload undoes it.
 * Nothing for a publication never boosted.
 *
 *   Boost · 3 parts
 *   (TR) Tom Reed   Like     on Jane Mock     Due Sat 9:27 AM     (✕)
 *   (JD) Jane Doe   Repost   on Tom Reed      Sent
 *   (JD) Jane Doe   Like     on Tom Reed      Failed: Publora is down   (↻)
 */
export function BoostSection({
	publication,
	channels,
}: {
	/** The publication's id: Publora's post group id. */
	publication: string;
	/** The org's channels, to name each post's account. */
	channels: Channel[];
}) {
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

	/** Shows `change` at once, runs `command` (a refusal a toast), then holds until the reload. */
	function changeBoost(change: BoostChange, command: () => Promise<unknown>) {
		startTransition(async () => {
			showBoostChange(change);
			await toastFailure(command());
			await reloadBoost();
		});
	}

	if (boost.state === "loading") {
		return <Skeleton className="h-16 w-full" label="Loading the boost" />;
	}
	if (boost.state === "failed" || boost.data.parts.length === 0) return null;
	const partNames: PartNames = {
		advocates: listLoaded(advocates),
		accounts: listLoaded(accounts),
		channels,
	};
	const parts = boost.data.parts;
	return (
		<section aria-label="Boost" className="flex flex-col gap-2">
			<h2 className="text-label-sm text-ink">
				Boost <span className="text-faint">· {plural(parts.length, "part", "parts")}</span>
			</h2>
			<ul className="flex flex-col">
				{parts.map((part) => (
					<BoostRow key={part.id} part={part} partNames={partNames} changeBoost={changeBoost} />
				))}
			</ul>
		</section>
	);
}

/** What a row names its advocate and its post's account by: the advocates, their accounts, and
 * the org's channels. */
type PartNames = { advocates: Advocate[]; accounts: PubloraAccount[]; channels: Channel[] };

/** The boost loaded with `change` shown on it; still loading or failed, as it is. */
export function applyBoostChangeToLoaded(boost: Loaded<Boost>, change: BoostChange): Loaded<Boost> {
	if (boost.state !== "ready") return boost;
	return { state: "ready", data: applyBoostChange(boost.data, change) };
}

/** What was loaded, or none while it loads or if it could not be. */
export function listLoaded<T>(loaded: Loaded<T[]>): T[] {
	if (loaded.state !== "ready") return [];
	return loaded.data;
}

/** How a part's standing reads: a failure in the danger colour, one over and done greyed. */
const standingClass = cva("shrink-0 text-body-sm", {
	variants: {
		status: {
			scheduled: "text-mute",
			sending: "text-mute",
			done: "text-faint",
			failed: "text-danger",
			cancelled: "text-faint line-through",
		},
	},
});

/**
 * One part, one line: its advocate's picture and name, the part, the post it is on, where it
 * stands, and what can be done with it.
 */
function BoostRow({
	part,
	partNames,
	changeBoost,
}: {
	part: BoostPart;
	partNames: PartNames;
	changeBoost: (change: BoostChange, command: () => Promise<unknown>) => void;
}) {
	const advocateAccount = findAdvocateAccount({ advocateId: part.advocateId, ...partNames });
	const advocateName = nameAdvocate(advocateAccount);
	return (
		<li className="flex min-h-10 items-center gap-3 text-body-md">
			<Avatar label={advocateName} url={findAccountPicture(advocateAccount)} size="sm" />
			<bdi className="w-36 shrink-0 truncate text-ink">{advocateName}</bdi>
			<span className="w-24 shrink-0 text-body-sm text-body">{labelPart(part)}</span>
			<span className="min-w-0 flex-1 truncate text-body-sm text-faint">
				on {nameOf(part.channel, partNames.channels)}
			</span>
			<span className={standingClass({ status: part.status })}>{describePartStanding(part)}</span>
			<PartAction part={part} changeBoost={changeBoost} />
		</li>
	);
}

/** The advocate's picture, from their account; none without one. */
export function findAccountPicture(account: PubloraAccount | null): string | null {
	if (account === null) return null;
	return account.pictureUrl;
}

/**
 * What can be done with a part: a waiting one taken off this post, a failed one tried again;
 * nothing for one sending, over, or just retried (until it is saved).
 */
function PartAction({
	part,
	changeBoost,
}: {
	part: BoostPart;
	changeBoost: (change: BoostChange, command: () => Promise<unknown>) => void;
}) {
	if (isPendingPart(part)) return null;
	if (part.status === "scheduled") {
		return (
			<IconButton
				label="Take off this post"
				hint="This advocate's part won't go out on this post, even rescheduled; their others stay."
				size="sm"
				icon={<X aria-hidden="true" />}
				onClick={() =>
					changeBoost({ kind: "cancelled", id: part.id }, () => api.cancelBoostPart(part.id))
				}
			/>
		);
	}
	if (part.status === "failed") {
		return (
			<IconButton
				label="Try again"
				hint="Goes out again now, paced by the advocate's account."
				size="sm"
				icon={<RotateCw aria-hidden="true" />}
				onClick={() =>
					changeBoost({ kind: "retried", id: part.id, at: Date.now() }, () =>
						api.retryBoostPart(part.id),
					)
				}
			/>
		);
	}
	return null;
}
