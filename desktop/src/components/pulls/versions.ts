import { ago } from "@xsocial/ui";

import type { Diff } from "@/api";

// A pull request's orders prepared before (page.tsx's bar): each a diff built at one head commit,
// kept as it was (its files in R2, never changed), so once someone pushes and the PR is prepared
// again, the order at the commit before can still be read, and the one at the new commit beside
// it. Only built ones are: a diff superseded lost its files, one under way or failed has no order
// yet. Pure.
//
//   (9f3c1d2 · 5 min. ago · latest ▾)
//   ┌──────────────────────────────┐
//   │ 9f3c1d2 · 5 min. ago · latest ✓ │
//   │ 1d5fe91 · 2 days ago           │
//   └──────────────────────────────┘

// The orders that can be shown: the PR's built diffs, newest first, as its diffs come.
export function builtOf(diffs: readonly Diff[]): Diff[] {
	return diffs.filter((diff) => diff.status === "built");
}

// The diff the member chose to read, `picked` by its id, while it is still one of the built ones;
// none when none was chosen (the latest shows), or the chosen one is gone.
export function pickedOf(diffs: readonly Diff[], picked: string | null): Diff | null {
	if (picked === null) return null;
	return builtOf(diffs).find((diff) => diff.id === picked) ?? null;
}

// How an order is named in the picker: its head commit, short, how long ago it was prepared, and
// "latest" for the newest.
//
//   9f3c1d2a… built 5 minutes ago, newest → "9f3c1d2 · 5 min. ago · latest"
export function versionName(diff: Diff, { latest, now }: { latest: boolean; now: number }): string {
	const name = `${diff.headSha.slice(0, 7)} · ${ago(diff.updatedAt, now)}`;
	if (latest) return `${name} · latest`;
	return name;
}
