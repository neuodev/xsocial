import type { Version } from "@xsocial/common";
import { ago, Button, type CursorPage, EmptyState, More, SidePeek, Skeleton } from "@xsocial/ui";

import { Unavailable } from "@/components/common/unavailable";
import { SnapshotsArt } from "@/components/content/strategy/art";
import { useFrame } from "@/hooks/frame";
import { type Pages, usePages } from "@/hooks/pages";

// A strategy's history (docs/strategy.md, §10): its versions in a side peek, the latest first,
// a page at a time as it scrolls, each with who saved it and when. Restore loads an older one
// into the form, to look at and save as the next version; nothing changes until Save. With no
// version yet, Linear's empty state, the snapshots on their line, in the middle of the peek.
//
//   ┌ History                                                         [×] ┐
//   │ Version 3   jane@acme.com · 2 hours ago                      Current │
//   │ Version 2   omar@acme.com · yesterday                       (Restore)│
//   │ Version 1   jane@acme.com · 3 days ago                      (Restore)│
//   └──────────────────────────────────────────────────────────────────────┘
export function History<T>({
	open,
	onClose,
	load,
	listKey,
	nameOf,
	onRestore,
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
				onClose={onClose}
			/>
		</SidePeek>
	);
}

type Versioned<T> = { strategy: T; version: Version | null };

function Versions<T>({
	load,
	listKey,
	nameOf,
	onRestore,
	onClose,
}: {
	load: (from: string | null) => Promise<CursorPage<Versioned<T>>>;
	listKey: string;
	nameOf: (userId: string) => string;
	onRestore: ((strategy: T) => void) | null;
	onClose: () => void;
}) {
	const [pages, more] = usePages(load, listKey, idOf);
	if (pages.state === "loading") return <VersionsLoading />;
	if (pages.state === "failed") return <Unavailable what="the history" />;
	if (pages.data.items.length === 0) {
		return (
			<EmptyState
				art={<SnapshotsArt />}
				title="Not saved yet"
				text="Each time this strategy is saved, it keeps a version here, with who saved it and when, to look back at and restore."
			/>
		);
	}
	return (
		<VersionList
			pages={pages.data}
			more={more}
			nameOf={nameOf}
			onRestore={restoring(onRestore, onClose)}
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

// A version's id, which the list keys it by: every one in a history has been saved.
function idOf<T>(versioned: Versioned<T>): string {
	if (versioned.version === null) return "unsaved";
	return versioned.version.id;
}

function VersionList<T>({
	pages,
	more,
	nameOf,
	onRestore,
}: {
	pages: Pages<Versioned<T>>;
	more: (from: string) => void;
	nameOf: (userId: string) => string;
	onRestore: ((strategy: T) => void) | null;
}) {
	return (
		<ul className="divide-y divide-hairline">
			{pages.items.map((versioned, at) => (
				<VersionRow
					key={idOf(versioned)}
					versioned={versioned}
					latest={at === 0}
					nameOf={nameOf}
					onRestore={onRestore}
				/>
			))}
			<More next={pages.next} onMore={more}>
				<RowSkeleton />
			</More>
		</ul>
	);
}

// One version: its number, who saved it and when, and Restore for an older one.
function VersionRow<T>({
	versioned,
	latest,
	nameOf,
	onRestore,
}: {
	versioned: Versioned<T>;
	latest: boolean;
	nameOf: (userId: string) => string;
	onRestore: ((strategy: T) => void) | null;
}) {
	const { version } = versioned;
	if (version === null) return null;
	return (
		<li className="flex h-12 items-center gap-3 px-8">
			<span className="w-20 shrink-0 text-label-sm text-ink tabular-nums">
				Version {version.number}
			</span>
			<span className="min-w-0 flex-1 truncate text-body-sm text-mute">
				{nameOf(version.savedBy)} · {ago(version.savedAt, Date.now())}
			</span>
			<RowAction latest={latest} onRestore={onRestore} strategy={versioned.strategy} />
		</li>
	);
}

// "Current" on the latest version; Restore on an older one, where the strategy can be edited.
function RowAction<T>({
	latest,
	onRestore,
	strategy,
}: {
	latest: boolean;
	onRestore: ((strategy: T) => void) | null;
	strategy: T;
}) {
	if (latest) return <span className="shrink-0 text-body-sm text-faint">Current</span>;
	if (onRestore === null) return null;
	return (
		<Button variant="ghost" onClick={() => onRestore(strategy)}>
			Restore
		</Button>
	);
}

function VersionsLoading() {
	return (
		<div className="divide-y divide-hairline">
			<span className="sr-only">Loading the history</span>
			<RowSkeleton />
			<RowSkeleton />
			<RowSkeleton />
		</div>
	);
}

function RowSkeleton() {
	return (
		<div className="flex h-12 items-center gap-3 px-8">
			<Skeleton className="h-4 w-20" />
			<Skeleton className="h-4 w-48" />
		</div>
	);
}
