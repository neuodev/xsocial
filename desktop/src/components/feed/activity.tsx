import { ExternalLink } from "lucide-react";

import type { Activity, Kind, Target as TargetData } from "@/api";
import { api } from "@/api";
import { Avatar } from "@/components/common/avatar";
import { IconButton } from "@/components/common/button";
import { Clamped } from "@/components/common/clamped";
import { ago, leadLabel } from "@/format";

const KIND_LABELS: Record<Kind, string> = {
	post: "Posted",
	comment: "Commented",
	reaction: "Reacted",
};

// One activity, read like a post on LinkedIn: the lead's picture and name, what they did and
// when, then what they wrote and, inset, the post it was on with its author's picture. The
// LinkedIn button is an icon in the corner. What people wrote is in any language, so its
// blocks take `dir="auto"` (right to left when they start in Arabic) and names sit in <bdi>,
// so an Arabic name cannot reorder the words around it.
export function ActivityCard({ activity }: { activity: Activity }) {
	return (
		<article className="rounded-md border border-hairline bg-canvas-elevated p-5 shadow-whisper">
			<ActivityBody activity={activity} />
		</article>
	);
}

// The card's content without its frame, for a card that shows more below it (a proposal).
export function ActivityBody({ activity }: { activity: Activity }) {
	return (
		<>
			<Header activity={activity} />
			<Text text={activity.text} />
			<Target target={activity.target} />
		</>
	);
}

// "[photo] Mohamed Hatem / Commented · 6 hr ago            [↗]"
function Header({ activity }: { activity: Activity }) {
	const label = leadLabel({ name: activity.leadName, linkedinUrl: activity.leadUrl });
	return (
		<div className="flex items-center gap-3">
			<Avatar label={label} url={activity.leadPicture} size="md" />
			<div className="min-w-0">
				<button
					type="button"
					className="block text-label-sm text-ink hover:text-link"
					onClick={() => api.openLinkedin(activity.leadUrl)}
				>
					<bdi>{label}</bdi>
				</button>
				<p className="text-body-sm text-mute">
					{KIND_LABELS[activity.kind]} · <When activity={activity} />
				</p>
			</div>
			<IconButton
				label="Open on LinkedIn"
				icon={<ExternalLink className="size-4" aria-hidden="true" />}
				className="ms-auto"
				onClick={() => api.openLinkedin(activity.url)}
			/>
		</div>
	);
}

// When they did it; for a reaction, which has no time of its own, when we found it.
function When({ activity }: { activity: Activity }) {
	const now = Date.now();
	if (activity.occurredAt === null) return <span>found {ago(activity.createdAt, now)}</span>;
	return <span>{ago(activity.occurredAt, now)}</span>;
}

function Text({ text }: { text: string | null }) {
	if (text === null) return null;
	return (
		<div className="mt-3">
			<Clamped text={text} lines={6} className="text-body-md text-ink" />
		</div>
	);
}

// The post a comment or reaction was made on, inset, headed by its author.
function Target({ target }: { target: TargetData | null }) {
	if (target === null) return null;
	return (
		<div className="mt-3 rounded-sm bg-hairline-soft p-3">
			<TargetAuthor target={target} />
			<TargetText text={target.text} />
		</div>
	);
}

// "[photo] Mahmoud Soliman, MSc's post", or "On a post" when the author is unknown.
function TargetAuthor({ target }: { target: TargetData }) {
	if (target.author === null) return <p className="text-body-sm text-mute">On a post</p>;
	return (
		<div className="flex items-center gap-2">
			<Avatar label={target.author} url={target.authorPicture} size="sm" />
			<p className="min-w-0 truncate text-body-sm text-mute">
				<bdi className="text-label-sm text-ink">{target.author}</bdi>'s post
			</p>
		</div>
	);
}

function TargetText({ text }: { text: string | null }) {
	if (text === null) return null;
	return (
		<div className="mt-2">
			<Clamped text={text} lines={3} className="text-body-md text-body" />
		</div>
	);
}
