import { IconButton, Notice, Page, PostCard, RefNote, Skeleton } from "@xsocial/ui";
import { ExternalLink, Trash2 } from "lucide-react";

import { api, attempt, type Ref } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { type Loaded, useCommand } from "@/hooks/command";

// The posts the user saved as refs, references for writing their own, from the extension's
// panel beside LinkedIn (a company's posts), the latest saved first, each as the page showed it
// with the user's note on it. Claude reads the same (list_refs).
export function Refs() {
	const [refs] = useCommand(api.refs);
	return (
		<Page eyebrow="Saved from LinkedIn for your own posts" title="Refs">
			<RefList refs={refs} />
		</Page>
	);
}

function RefList({ refs }: { refs: Loaded<Ref[]> }) {
	if (refs.state === "loading") return <Loading />;
	if (refs.state === "failed") return <Unavailable what="your refs" />;
	if (refs.data.length === 0) return <Empty />;
	const now = Date.now();
	return (
		<ul className="flex flex-col gap-4">
			{refs.data.map((saved) => (
				<RefItem key={saved.id} saved={saved} now={now} />
			))}
		</ul>
	);
}

// One ref: the post, the buttons to open it on LinkedIn and to remove it, and the user's note.
function RefItem({ saved, now }: { saved: Ref; now: number }) {
	return (
		<li>
			<PostCard post={saved} now={now} action={<Actions saved={saved} />}>
				<RefNote
					note={saved.note}
					save={(note) => attempt(() => api.setRefNote({ id: saved.id, note }))}
				/>
			</PostCard>
		</li>
	);
}

function Actions({ saved }: { saved: Ref }) {
	return (
		<div className="flex shrink-0 gap-2">
			<IconButton
				label="Open on LinkedIn"
				icon={<ExternalLink aria-hidden="true" className="size-4" />}
				onClick={() => attempt(() => api.openLinkedin(saved.url))}
			/>
			<IconButton
				label="Remove this ref"
				hint="Xsocial forgets it and your note. Saving it again from LinkedIn brings the post back, without the note."
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={() => attempt(() => api.removeRef(saved.id))}
			/>
		</div>
	);
}

// No ref yet: where they come from.
function Empty() {
	return (
		<Notice tone="info" title="No refs yet">
			Open a company's posts on LinkedIn with the Xsocial extension's panel beside it, and save the
			posts you want to learn from. They show here, and Claude reads them when you write your own.
		</Notice>
	);
}

// Two refs' shape while they load: author, words, a photo.
function Loading() {
	return (
		<div className="flex flex-col gap-4">
			<span className="sr-only">Loading your refs</span>
			<RefSkeleton />
			<RefSkeleton />
		</div>
	);
}

function RefSkeleton() {
	return (
		<div className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-4">
			<div className="flex items-center gap-3">
				<Skeleton className="size-9 rounded-full" />
				<Skeleton className="h-4 w-40" />
				<Skeleton className="ms-auto size-8 rounded-full" />
				<Skeleton className="size-8 rounded-full" />
			</div>
			<Skeleton className="h-4 w-full" />
			<Skeleton className="h-4 w-2/3" />
			<Skeleton className="h-40 w-full" />
		</div>
	);
}
