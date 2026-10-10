import { ExternalLink } from "lucide-react";
import type { ReactNode } from "react";

import type { Activity, Kind, Target as TargetData } from "@/api";
import { api, attempt } from "@/api";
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

// "[photo] Mohamed Hatem / Commented · 6 hr ago            [↗]". The photo and the name open the
// lead's profile; the icon opens the post or comment. A failure to open shows as a toast.
function Header({ activity }: { activity: Activity }) {
	const label = leadLabel({ name: activity.leadName, linkedinUrl: activity.leadUrl });
	const openProfile = () => attempt(() => api.openLinkedin(activity.leadUrl));
	return (
		<div className="flex items-center gap-3">
			<button
				type="button"
				aria-hidden="true"
				tabIndex={-1}
				className="shrink-0 cursor-pointer rounded-full"
				onClick={openProfile}
			>
				<Avatar label={label} url={activity.leadPicture} size="md" />
			</button>
			<div className="min-w-0">
				<button
					type="button"
					title="Open their LinkedIn profile"
					className="block cursor-pointer text-label-sm text-ink hover:text-link hover:underline"
					onClick={openProfile}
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
				onClick={() => attempt(() => api.openLinkedin(activity.url))}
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

// "[photo] Mahmoud Soliman, MSc's post", or "On a post" when the author is unknown. The photo and
// the name open the author's page when it is known.
function TargetAuthor({ target }: { target: TargetData }) {
	if (target.author === null) return <p className="text-body-sm text-mute">On a post</p>;
	return (
		<div className="flex items-center gap-2">
			<AuthorLink url={target.authorUrl} hidden>
				<Avatar label={target.author} url={target.authorPicture} size="sm" />
			</AuthorLink>
			<p className="min-w-0 truncate text-body-sm text-mute">
				<AuthorLink url={target.authorUrl}>
					<bdi className="text-label-sm text-ink hover:text-link hover:underline">
						{target.author}
					</bdi>
				</AuthorLink>
				's post
			</p>
		</div>
	);
}

// Opens the author's LinkedIn page; just its content when the page is not known (activities
// collected before the app stored it may lack one). `hidden` leaves a duplicate of the name, the
// photo, out of the tab order and screen readers.
function AuthorLink({
	url,
	hidden = false,
	children,
}: {
	url: string | null;
	hidden?: boolean;
	children: ReactNode;
}) {
	if (url === null) return children;
	return (
		<button
			type="button"
			title="Open their LinkedIn page"
			aria-hidden={hidden}
			tabIndex={hidden ? -1 : 0}
			className="shrink-0 cursor-pointer"
			onClick={() => attempt(() => api.openLinkedin(url))}
		>
			{children}
		</button>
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
