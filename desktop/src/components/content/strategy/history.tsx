import type { Version } from "@xsocial/common";
import {
	ago,
	type CursorPage,
	EmptyState,
	IconButton,
	More,
	SidePeek,
	Skeleton,
} from "@xsocial/ui";
import { RotateCcw, Trash2 } from "lucide-react";
import { useState } from "react";

import { toastFailure } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { SnapshotsArt } from "@/components/content/strategy/art";
import { memberOf } from "@/components/issues/people";
import { MemberAvatar } from "@/components/org/avatar";
import { useDirectory } from "@/components/org/directory";
import { useFrame } from "@/hooks/frame";
import { type Pages, usePages } from "@/hooks/pages";

// A strategy's history (docs/strategy.md, §10): its versions in a side peek, the latest first,
// a page at a time as it scrolls, Linear-style: each a quiet row, who published it (their
// initials, then their email) and when, filling softly on hover, where its actions show at its
// end, icons named in their tooltips. Restore loads an older version into the draft, to look at
// and publish; Delete drops it for good, at once (the row goes as it is pressed, back with a
// toast should the API refuse), the others keeping their numbers. The current one is the
// strategy itself: "Current", neither. With no version yet, Linear's empty state, the snapshots
// on their line, in the middle of the peek.
//
//   ┌ History                                                           [×] ┐
//   │ (J) Version 3   jane@acme.com · 2 hours ago                    Current │
//   │ (O) Version 2   omar@acme.com · yesterday                     [↺] [🗑] │ ← hovered
//   │ (J) Version 1   jane@acme.com · 3 days ago                             │
//   └────────────────────────────────────────────────────────────────────────┘
export function History<T>({
	open,
	onClose,
	load,
	listKey,
	nameOf,
	onRestore,
	onDelete,
}: {
	open: boolean;
	onClose: () => void;
	// A page of the versions from `from` on, the latest first.
	load: (from: string | null) => Promise<CursorPage<{ strategy: T; version: Version | null }>>;
	// What names this list, so another strategy's starts afresh.
	listKey: string;
	// Who a user id is, by their email; the id itself for someone no longer in the org.
	nameOf: (userId: string) => string;
	// Loads an older version into the form; null where it cannot be edited.
	onRestore: ((strategy: T) => void) | null;
	// Deletes an older version, by its id; null where it cannot be edited.
	onDelete: ((id: string) => Promise<unknown>) | null;
}) {
	const { panel } = useFrame();
	if (!open) return null;
	return (
		<SidePeek
			open
			onOpenChange={(next) => {
				if (!next) onClose();
			}}
			title="History"
			container={panel}
			actions={<span className="text-label-sm text-ink">History</span>}
		>
			<Versions
				load={load}
				listKey={listKey}
				nameOf={nameOf}
				onRestore={onRestore}
				onDelete={onDelete}
				onClose={onClose}
			/>
		</SidePeek>
	);
}

type Versioned<T> = { strategy: T; version: Version | null };

// What an older version's row can do: each null where the strategy can't be edited.
type Actions<T> = {
	onRestore: ((strategy: T) => void) | null;
	onDelete: ((id: string) => void) | null;
};

function Versions<T>({
	load,
	listKey,
	nameOf,
	onRestore,
	onDelete,
	onClose,
}: {
	load: (from: string | null) => Promise<CursorPage<Versioned<T>>>;
	listKey: string;
	nameOf: (userId: string) => string;
	onRestore: ((strategy: T) => void) | null;
	onDelete: ((id: string) => Promise<unknown>) | null;
	onClose: () => void;
}) {
	const [versionPages, more] = usePages(load, listKey, { id: idOf, topics: ["strategy"] });
	const { gone, deleteAtOnce } = useDeleting(onDelete);
	if (versionPages.state === "loading") return <VersionsLoading />;
	if (versionPages.state === "failed") return <Unavailable what="the history" />;
	if (versionPages.data.items.length === 0) {
		return (
			<EmptyState
				art={<SnapshotsArt />}
				title="Not published yet"
				text="Each time this strategy is published, it keeps a version here, with who published it and when, to look back at and restore."
			/>
		);
	}
	return (
		<VersionList
			pages={versionPages.data}
			gone={gone}
			more={more}
			nameOf={nameOf}
			actions={{ onRestore: restoring(onRestore, onClose), onDelete: deleteAtOnce }}
		/>
	);
}

// What Restore does: loads the version into the form and closes the peek, to show it there.
function restoring<T>(
	onRestore: ((strategy: T) => void) | null,
	onClose: () => void,
): ((strategy: T) => void) | null {
	if (onRestore === null) return null;
	return (strategy) => {
		onRestore(strategy);
		onClose();
	};
}

// Deleting a version at once: its row goes as Delete is pressed (`gone`, the ids on their way
// out), before the API answers; the list then reloads without it as the app says it changed. Back
// in its place, with a toast saying why (`toastFailure`), should the API refuse it.
//
//   pressed      → gone: {v2}   the row hidden
//   API refused  → gone: {}     the row back, a toast
function useDeleting(onDelete: ((id: string) => Promise<unknown>) | null): {
	gone: ReadonlySet<string>;
	deleteAtOnce: ((id: string) => void) | null;
} {
	const [gone, setGone] = useState<ReadonlySet<string>>(new Set());
	if (onDelete === null) return { gone, deleteAtOnce: null };

	async function deleteAtOnce(id: string) {
		if (onDelete === null) return;
		setGone((was) => new Set([...was, id]));
		const deleted = await toastFailure(onDelete(id));
		if (deleted) return;
		setGone((was) => new Set([...was].filter((each) => each !== id)));
	}

	return { gone, deleteAtOnce };
}

// A version's id, which the list keys it by: every one in a history has been saved.
function idOf<T>(versioned: Versioned<T>): string {
	if (versioned.version === null) return "unsaved";
	return versioned.version.id;
}

function VersionList<T>({
	pages,
	gone,
	more,
	nameOf,
	actions,
}: {
	pages: Pages<Versioned<T>>;
	gone: ReadonlySet<string>;
	more: (from: string) => void;
	nameOf: (userId: string) => string;
	actions: Actions<T>;
}) {
	const latest = pages.items.at(0);
	const shown = pages.items.filter((versioned) => !gone.has(idOf(versioned)));
	return (
		<ul className="flex flex-col py-2">
			{shown.map((versioned) => (
				<VersionRow
					key={idOf(versioned)}
					versioned={versioned}
					current={versioned === latest}
					nameOf={nameOf}
					actions={actions}
				/>
			))}
			<More next={pages.next} onMore={more}>
				<RowSkeleton />
			</More>
		</ul>
	);
}

// One version: who published it (their disc, from the org's members: org/directory.ts), its
// number, their name and when, and at its end "Current" for the latest, or an older one's
// actions, showing on hover or focus.
function VersionRow<T>({
	versioned,
	current,
	nameOf,
	actions,
}: {
	versioned: Versioned<T>;
	current: boolean;
	nameOf: (userId: string) => string;
	actions: Actions<T>;
}) {
	const members = useDirectory();
	const { version } = versioned;
	if (version === null) return null;
	const by = nameOf(version.savedBy);
	return (
		<li className="group flex h-10 items-center gap-3 px-6 transition-colors focus-within:bg-hairline-soft hover:bg-hairline-soft">
			<MemberAvatar member={memberOf(members, version.savedBy)} size="sm" />
			<span className="shrink-0 text-label-sm text-ink tabular-nums">Version {version.number}</span>
			<span className="min-w-0 flex-1 truncate text-body-sm text-mute">
				{by} · {ago(version.savedAt, Date.now())}
			</span>
			<RowEnd current={current} id={version.id} strategy={versioned.strategy} actions={actions} />
		</li>
	);
}

// "Current" on the latest version; on an older one, Restore and Delete, where the strategy can be
// edited, out of sight until the row is hovered or focused.
function RowEnd<T>({
	current,
	id,
	strategy,
	actions,
}: {
	current: boolean;
	id: string;
	strategy: T;
	actions: Actions<T>;
}) {
	if (current) return <span className="shrink-0 text-body-sm text-faint">Current</span>;
	return (
		<span className="flex shrink-0 items-center gap-1 opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
			<Restore strategy={strategy} onRestore={actions.onRestore} />
			<Delete id={id} onDelete={actions.onDelete} />
		</span>
	);
}

function Restore<T>({
	strategy,
	onRestore,
}: {
	strategy: T;
	onRestore: ((strategy: T) => void) | null;
}) {
	if (onRestore === null) return null;
	return (
		<IconButton
			label="Restore this version"
			hint="Loads it into the draft, to look at and publish."
			size="sm"
			icon={<RotateCcw aria-hidden="true" />}
			onClick={() => onRestore(strategy)}
		/>
	);
}

function Delete({ id, onDelete }: { id: string; onDelete: ((id: string) => void) | null }) {
	if (onDelete === null) return null;
	return (
		<IconButton
			label="Delete this version"
			hint="For good; the others keep their numbers."
			size="sm"
			icon={<Trash2 aria-hidden="true" />}
			onClick={() => onDelete(id)}
		/>
	);
}

function VersionsLoading() {
	return (
		<div className="flex flex-col py-2">
			<span className="sr-only">Loading the history</span>
			<RowSkeleton />
			<RowSkeleton />
			<RowSkeleton />
		</div>
	);
}

function RowSkeleton() {
	return (
		<div className="flex h-10 items-center gap-3 px-6">
			<Skeleton className="size-6 rounded-full" />
			<Skeleton className="h-4 w-16" />
			<Skeleton className="h-4 w-48" />
		</div>
	);
}
