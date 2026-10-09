import type { Activity, Kind } from "@/api";
import { api } from "@/api";
import { Button } from "@/components/common/button";
import { Clamped } from "@/components/common/clamped";
import { ago, leadLabel } from "@/format";

const KIND_LABELS: Record<Kind, string> = {
	post: "Posted",
	comment: "Commented",
	reaction: "Reacted",
};

// One activity: who did what and when, what they wrote, and the post it was on. What people
// wrote is in any language, so its blocks take `dir="auto"` (right to left when they start in
// Arabic) and names inside a line sit in <bdi>, so an Arabic name cannot reorder the words around
// it.
export function ActivityCard({ activity }: { activity: Activity }) {
	const lead = { name: activity.leadName, linkedinUrl: activity.leadUrl };
	return (
		<article className="rounded-md border border-hairline bg-canvas-elevated p-5 shadow-whisper">
			<div className="flex items-center gap-2">
				<span className="font-mono text-eyebrow text-mute uppercase">
					{KIND_LABELS[activity.kind]}
				</span>
				<button
					type="button"
					className="text-label-sm text-ink hover:text-link"
					onClick={() => api.openLinkedin(activity.leadUrl)}
				>
					<bdi>{leadLabel(lead)}</bdi>
				</button>
				<When activity={activity} />
			</div>
			<Text text={activity.text} />
			<Target activity={activity} />
			<div className="mt-4">
				<Button variant="ghost" onClick={() => api.openLinkedin(activity.url)}>
					Open on LinkedIn
				</Button>
			</div>
		</article>
	);
}

// When they did it; for a reaction, which has no time of its own, when we found it.
function When({ activity }: { activity: Activity }) {
	const now = Date.now();
	if (activity.occurredAt === null) {
		return (
			<span className="ms-auto text-body-sm text-mute">found {ago(activity.createdAt, now)}</span>
		);
	}
	return <span className="ms-auto text-body-sm text-mute">{ago(activity.occurredAt, now)}</span>;
}

function Text({ text }: { text: string | null }) {
	if (text === null) return null;
	return (
		<div className="mt-3">
			<Clamped text={text} lines={6} className="text-body-md text-ink" />
		</div>
	);
}

// The post a comment or reaction was made on, inset.
function Target({ activity }: { activity: Activity }) {
	const { target } = activity;
	if (target === null) return null;
	return (
		<div className="mt-3 rounded-sm bg-hairline-soft p-3">
			<TargetAuthor author={target.author} />
			<TargetText text={target.text} />
		</div>
	);
}

function TargetAuthor({ author }: { author: string | null }) {
	if (author === null) return <p className="text-body-sm text-mute">On a post</p>;
	return (
		<p className="text-body-sm text-mute">
			On <bdi>{author}</bdi>'s post
		</p>
	);
}

function TargetText({ text }: { text: string | null }) {
	if (text === null) return null;
	return (
		<div className="mt-1">
			<Clamped text={text} lines={3} className="text-body-md text-body" />
		</div>
	);
}
