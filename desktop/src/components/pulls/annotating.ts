import type { RepositoryId } from "@xsocial/common";
import { startTransition, useOptimistic, useRef, useState } from "react";

import { type Annotation, api, type Side, toastFailure } from "@/api";
import { ALL_BUT_EVERYTHING } from "@/changes";
import { memberOf, type Team } from "@/components/issues/people";
import { type Change, changed } from "@/components/pulls/threads";
import { cacheOf, type Loaded, useCommand } from "@/hooks/command";

// A pull request's annotations on its page (docs/pulls.md §6.5): loaded with the page's cache, so
// a page opened again shows them at once, and loaded again as any desktop of the org changes
// them (the "annotations" topic); each action optimistic (AGENTS.md, React): shown at once,
// made, then held until they load again, a failure toasted and undone by that load. What is
// being written in a box (the lines selected, a reply) is kept here too, so a box scrolled out of
// the virtual list and back keeps its text.

// Lines to annotate, as the box annotating the lines selected makes them.
export type Made = {
	path: string;
	side: Side;
	startLine: number;
	endLine: number;
	commit: string;
	body: string | null;
};

// The annotations, and the actions on them.
export type Annotating = {
	annotations: readonly Annotation[];
	team: Team;
	// Whether the member is one of the org's admins, who removes anyone's.
	admin: boolean;
	annotate: (made: Made) => void;
	edit: (id: string, body: string | null) => void;
	resolve: (id: string, resolved: boolean) => void;
	remove: (id: string) => void;
	reply: (id: string, body: string) => void;
	editReply: (id: string, body: string) => void;
	removeReply: (id: string) => void;
	// The resolved threads shown open, by id: a resolved one shows folded to a line at first.
	unfolded: ReadonlySet<string>;
	unfold: (id: string, open: boolean) => void;
	// What is being written in each box, by its key ("draft", "reply:<id>"), read as it mounts.
	writing: Map<string, string>;
};

// The annotations as last answered, by PR, for a page opened again.
const ANNOTATIONS = cacheOf<readonly Annotation[]>();

// The topics the annotations load again on: theirs, and anything (a sign-in, the org switched).
const UNSHOWN = ALL_BUT_EVERYTHING.filter((topic) => topic !== "annotations");

// The id a new annotation or reply shows under until the app answers: "pending:<n>". Nothing is
// done to one under it (replying to one not made yet), its actions waiting for its own id.
export function isPending(id: string): boolean {
	return id.startsWith("pending:");
}

// The annotations of the pull request `pull` (its repository's id and number), named `key`.
export function useAnnotating({
	pull,
	key,
	team,
}: {
	pull: { repositoryId: RepositoryId; number: number };
	key: string;
	team: Team;
}): Annotating {
	const [loaded, reload] = useCommand(
		async () => (await api.annotations(pull)).annotations,
		`annotations\n${key}`,
		{ unshown: UNSHOWN, cache: ANNOTATIONS },
	);
	const [annotations, show] = useOptimistic(listOf(loaded), changed);
	const [unfolded, setUnfolded] = useState<ReadonlySet<string>>(new Set());
	const writing = useRef(new Map<string, string>()).current;
	const me = team.me;

	// Shows `change` at once (none: nothing to show, the member not known yet), runs `run`, then
	// holds it until the annotations load again.
	function act(change: Change | null, run: () => Promise<unknown>) {
		startTransition(async () => {
			if (change !== null) show(change);
			await toastFailure(run());
			await reload();
		});
	}

	// A stand-in made now by the member, its id unique among those made at once; none before the
	// member is known.
	const made = useRef(0);
	function stamped(): {
		id: string;
		createdBy: string;
		createdAt: number;
		updatedAt: number;
	} | null {
		if (me === null) return null;
		made.current += 1;
		const now = Date.now();
		return { id: `pending:${made.current}`, createdBy: me, createdAt: now, updatedAt: now };
	}

	return {
		annotations,
		team,
		admin: memberOf(team.members, me)?.role === "admin",
		annotate: (asked) => {
			const run = () => api.annotate({ ...pull, annotation: asked });
			act(addedOf({ asked, pull, stamp: stamped() }), run);
		},
		edit: (id, body) => act({ kind: "edit", id, body }, () => api.editAnnotation({ id, body })),
		resolve: (id, resolved) => {
			const run = () => api.resolveAnnotation({ id, resolved });
			const at = Date.now();
			if (!resolved) return act({ kind: "resolve", id, by: null, at }, run);
			act(me === null ? null : { kind: "resolve", id, by: me, at }, run);
		},
		remove: (id) => act({ kind: "remove", id }, () => api.removeAnnotation(id)),
		reply: (id, body) => {
			const stamp = stamped();
			const reply = stamp === null ? null : { ...stamp, annotationId: id, body };
			const run = () => api.replyToAnnotation({ id, body });
			act(reply === null ? null : { kind: "reply", reply }, run);
		},
		editReply: (id, body) => {
			act({ kind: "edit-reply", id, body }, () => api.editAnnotationReply({ id, body }));
		},
		removeReply: (id) => act({ kind: "remove-reply", id }, () => api.removeAnnotationReply(id)),
		unfolded,
		unfold: (id, open) =>
			setUnfolded((before) => {
				const next = new Set(before);
				if (open) next.add(id);
				else next.delete(id);
				return next;
			}),
		writing,
	};
}

// A new annotation shown before the app answers, under its stand-in `stamp`; none without one.
function addedOf({
	asked,
	pull,
	stamp,
}: {
	asked: Made;
	pull: { repositoryId: RepositoryId; number: number };
	stamp: { id: string; createdBy: string; createdAt: number; updatedAt: number } | null;
}): Change | null {
	if (stamp === null) return null;
	const annotation: Annotation = {
		...asked,
		...stamp,
		repositoryId: pull.repositoryId,
		number: pull.number,
		resolvedBy: null,
		resolvedAt: null,
		replies: [],
	};
	return { kind: "add", annotation };
}

// No annotations: one list, so the rows aren't placed again each render while they load.
const NONE: readonly Annotation[] = [];

// The annotations as loaded; none while they load, or when they couldn't be (the toast says why).
function listOf(loaded: Loaded<readonly Annotation[]>): readonly Annotation[] {
	if (loaded.state !== "ready") return NONE;
	return loaded.data;
}
