import { IconButton, More, Notice, PostCard, RefNote, Skeleton } from "@xsocial/ui";
import { ExternalLink, Trash2 } from "lucide-react";

import { api, attempt, type Ref } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import type { Loaded } from "@/hooks/command";
import { type Pages, usePages } from "@/hooks/pages";

// Content's Refs section: what the org saved to learn from for its own posts, the latest saved
// first, a page at a time as it scrolls, each with its note. Posts show as the page showed them;
// links and texts, for now, in the same card (their own come next). Claude reads the same
// (list_refs).
export function Refs() {
	const [refs, more] = usePages(
		(from) => api.refs(EVERY, from),
		"refs",
		(saved) => saved.id,
	);
	return <RefList refs={refs} more={more} />;
}

// Every ref, of any kind, tag or words.
const EVERY = { kind: null, tag: null, search: null };

function RefList({ refs, more }: { refs: Loaded<Pages<Ref>>; more: (from: string) => void }) {
	if (refs.state === "loading") return <Loading />;
	if (refs.state === "failed") return <Unavailable what="your refs" />;
	if (refs.data.items.length === 0) return <Empty />;
	const now = Date.now();
	return (
		<>
			<ul className="flex flex-col gap-4">
				{refs.data.items.map((saved) => (
					<RefItem key={saved.id} saved={saved} now={now} />
				))}
			</ul>
			<More next={refs.data.next} onMore={more}>
				<RefSkeleton />
			</More>
		</>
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
			<Open saved={saved} />
			<IconButton
				label="Remove this ref"
				hint="Xsocial forgets it and your note. Saving it again from LinkedIn brings the post back, without the note."
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={() => attempt(() => api.removeRef(saved.id))}
			/>
		</div>
	);
}

// Opens a post on LinkedIn; nothing for a link or a text, which the window opens nowhere yet.
function Open({ saved }: { saved: Ref }) {
	const { url } = saved;
	if (saved.kind !== "linkedin-post" || url === null) return null;
	return (
		<IconButton
			label="Open on LinkedIn"
			icon={<ExternalLink aria-hidden="true" className="size-4" />}
			onClick={() => attempt(() => api.openLinkedin(url))}
		/>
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
