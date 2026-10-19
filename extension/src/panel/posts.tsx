import type { Post } from "@xsocial/common";
import { Button, Notice, PostCard, Skeleton, toast } from "@xsocial/ui";
import { Check } from "lucide-react";
import { useState } from "react";

import { type Listed, tally, useListed } from "@/panel/listed";
import { Outdated, Unreachable } from "@/panel/profile";

// The panel beside a page of LinkedIn posts (a company's posts): each post the page has shown,
// in its order, to save as a ref, a reference for the user's own posts, which the window's Refs
// screen lists and Claude reads (list_refs). It follows the page as the user scrolls and LinkedIn
// loads more (listed.ts).
export function Posts({ tabId }: { tabId: number }) {
	const { listed, saved, save, retry } = useListed(tabId);
	return <Body listed={listed} saved={saved} save={save} retry={retry} />;
}

type Save = (post: Post) => Promise<string | null>;

function Body({
	listed,
	saved,
	save,
	retry,
}: {
	listed: Listed;
	saved: ReadonlySet<string>;
	save: Save;
	retry: () => void;
}) {
	if (listed.state === "loading") return <Loading />;
	if (listed.state === "failed") return <Unreachable error={listed.error} retry={retry} />;
	if (listed.state === "outdated") return <Outdated versions={listed.versions} retry={retry} />;
	if (listed.posts.length === 0) return <Empty />;
	return <List posts={listed.posts} saved={saved} save={save} />;
}

function List({ posts, saved, save }: { posts: Post[]; saved: ReadonlySet<string>; save: Save }) {
	const now = Date.now();
	return (
		<div className="flex flex-col gap-3">
			<p className="px-1 text-body-sm text-mute">{tally(posts, saved)}</p>
			<ul className="flex flex-col gap-4">
				{posts.map((post) => (
					<li key={post.urn}>
						<PostCard
							post={post}
							now={now}
							action={<SaveButton post={post} saved={saved.has(post.urn)} save={save} />}
						/>
					</li>
				))}
			</ul>
		</div>
	);
}

// "Save" saves the post as the page shows it now; "Saved", with a check, once it is a ref. A
// failure shows as a toast, the button ready to try again.
function SaveButton({ post, saved, save }: { post: Post; saved: boolean; save: Save }) {
	const [saving, setSaving] = useState(false);
	if (saved) return <SavedMark />;
	async function onSave() {
		setSaving(true);
		const error = await save(post);
		setSaving(false);
		if (error !== null) toast(`Couldn't save this post: ${error}`);
	}
	return (
		<Button variant="ghost" onClick={onSave} disabled={saving} className="shrink-0">
			<SaveLabel saving={saving} />
		</Button>
	);
}

function SaveLabel({ saving }: { saving: boolean }) {
	if (saving) return "Saving…";
	return "Save";
}

function SavedMark() {
	return (
		<span className="flex h-8 shrink-0 items-center gap-1.5 px-2 text-button-md text-mute">
			<Check className="size-4" aria-hidden="true" />
			Saved
		</span>
	);
}

// The page shows no post yet: LinkedIn draws them as it loads, and the panel keeps reading.
function Empty() {
	return (
		<Notice tone="info" title="No posts on this page yet">
			They show here as LinkedIn loads them. Scroll the page to load more.
		</Notice>
	);
}

// Two posts' shape while the page is read and the app answers: author, words, counts.
function Loading() {
	return (
		<div className="flex flex-col gap-4">
			<span className="sr-only">Reading the posts on this page</span>
			<PostSkeleton />
			<PostSkeleton />
		</div>
	);
}

function PostSkeleton() {
	return (
		<div className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-4">
			<div className="flex items-center gap-3">
				<Skeleton className="size-9 rounded-full" />
				<Skeleton className="h-4 w-32" />
				<Skeleton className="ms-auto h-8 w-16 rounded-full" />
			</div>
			<Skeleton className="h-4 w-full" />
			<Skeleton className="h-4 w-3/4" />
			<Skeleton className="h-32 w-full" />
		</div>
	);
}
