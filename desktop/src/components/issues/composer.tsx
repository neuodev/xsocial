import { type IssueId, type ProjectId, safe, type UserId } from "@xsocial/common";
import { Button, Dialog, TextEditor } from "@xsocial/ui";
import { Plus } from "lucide-react";
import { useState } from "react";

import { api, type IssuePriority, type IssueStatus, type NewIssue } from "@/api";
import type { Team } from "@/components/issues/people";
import {
	AssigneePicker,
	DuePicker,
	LabelsPicker,
	PriorityPicker,
	ProjectPicker,
	StatusPicker,
} from "@/components/issues/pickers";
import { toast, toastDone } from "@/toasts";

/**
 * Where a new issue starts: its status, priority and assignee, from the page and the group it is
 * made in, the issue it is a step of and the project it is in (grouping.ts, `seedOf`).
 */
export type Seed = {
	/** The group's status, else "todo" for a sub-issue, else the page's ("backlog" on Backlog). */
	status: IssueStatus;
	/** Its priority: "none". */
	priority: IssuePriority;
	/** Who has it: the one asking on My issues, else no one (null). */
	assigneeId: UserId | null;
	/** The issue it is a step of, made from that issue's page; else null. */
	parentId: IssueId | null;
	/** The project it is in, made from that project (or under one of its issues); else null. */
	projectId: ProjectId | null;
};

/**
 * Linear's New issue: a title, a description, and its properties as chips, then "Create issue",
 * the dialog's one primary action, which ⌘↵ presses too. Optimistic: it closes at once, the
 * issue showing in its list as it reloads, and says "#42 created" in a toast once made; refused,
 * the toast says why and it opens again with all that was written (`onRefused`).
 *
 *   ┌ (Work) › New issue ──────────────────────────────── [×] ┐
 *   │ Issue title                                             │
 *   │ Add a description…                                      │
 *   │ (○ Todo) (--- No priority) (◯ Assignee) (🏷) (🗓)       │
 *   │                                         (+ Create issue)│
 *   └─────────────────────────────────────────────────────────┘
 *
 * Mounted only while open (`opening` given), so each opening starts afresh from it: a seed's
 * empty draft (`draftOf`), or a refused one.
 */
export function Composer({
	opening,
	team,
	today,
	onClose,
	onRefused,
}: {
	/** The draft it opens with; null while it is closed. */
	opening: Draft | null;
	team: Team;
	today: Date;
	onClose: () => void;
	/** Opens it again with `draft`, the app having refused to make it. */
	onRefused: (draft: Draft) => void;
}) {
	if (opening === null) return null;
	return (
		<Dialog
			open
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
			context="Work"
			title={titleOf(opening)}
			size="medium"
		>
			<Form opening={opening} team={team} today={today} onClose={onClose} onRefused={onRefused} />
		</Dialog>
	);
}

/** The dialog's title: "New sub-issue" for a step of another, else "New issue". */
function titleOf(draft: Draft): string {
	if (draft.parentId !== null) return "New sub-issue";
	return "New issue";
}

/** What is being written: the issue as it will be made. */
export type Draft = NewIssue;

/** A new issue's empty draft, starting from `seed`: no title, description, due day, label or idea. */
export function draftOf(seed: Seed): Draft {
	return { title: "", description: null, dueOn: null, labelIds: [], ideaIds: [], ...seed };
}

/**
 * The dialog's body: the title and description written, the properties picked as chips, and
 * Create issue, which closes the dialog and makes the issue (see `Composer`).
 */
function Form({
	opening,
	team,
	today,
	onClose,
	onRefused,
}: {
	/** The draft it starts from, written over as the user types and picks. */
	opening: Draft;
	team: Team;
	today: Date;
	onClose: () => void;
	/** Opens the dialog again with `draft`, the app having refused to make it. */
	onRefused: (draft: Draft) => void;
}) {
	const [draft, setDraft] = useState<Draft>(opening);

	/**
	 * Pressed with no title: the title says it needs one, rather than the button being disabled
	 * with no word why; typing clears it.
	 */
	const [untitled, setUntitled] = useState(false);

	/** Writes `part` over the draft: `{ status: "done" }` changes its status alone. */
	const change = (part: Partial<Draft>) => setDraft((before) => ({ ...before, ...part }));

	/**
	 * Closes at once and makes it, saying its number; refused, opens again with what was written.
	 * With no title, says one is needed instead.
	 */
	async function create() {
		if (draft.title.trim() === "") return setUntitled(true);
		onClose();
		const number = await madeNumber(draft);
		if (number === null) return onRefused(draft);
		toastDone(`#${number} created`);
	}

	return (
		<div className="flex flex-col gap-3">
			<TextEditor
				value={draft.title}
				onChange={(title) => {
					change({ title });
					setUntitled(false);
				}}
				label="Issue title"
				placeholder="Issue title"
				format="line"
				focusOnMount
				onSubmit={create}
				className="text-heading-md text-ink"
			/>
			<Untitled shown={untitled} />
			<TextEditor
				value={textOf(draft.description)}
				onChange={(text) => change({ description: descriptionOf(text) })}
				label="Description"
				placeholder="Add a description…"
				format="markdown"
				onSubmit={create}
				className="min-h-16 text-body-md text-ink"
			/>
			<div className="flex flex-wrap items-center gap-1.5">
				<StatusPicker look="chip" status={draft.status} onChange={(status) => change({ status })} />
				<PriorityPicker
					look="chip"
					priority={draft.priority}
					onChange={(priority) => change({ priority })}
				/>
				<AssigneePicker
					look="chip"
					assigneeId={draft.assigneeId}
					members={team.members}
					me={team.me}
					onChange={(assigneeId) => change({ assigneeId })}
				/>
				<LabelsPicker
					has={team.labels.filter((label) => draft.labelIds.includes(label.id))}
					labels={team.labels}
					onChange={(labelIds) => change({ labelIds })}
				/>
				<DuePicker dueOn={draft.dueOn} today={today} onChange={(dueOn) => change({ dueOn })} />
				<ProjectPicker
					projectId={draft.projectId}
					known={null}
					onChange={(projectId) => change({ projectId })}
				/>
			</div>
			<div className="flex items-center justify-end pt-1">
				<Button variant="primary" icon={<Plus aria-hidden="true" />} onClick={create}>
					Create issue
				</Button>
			</div>
		</div>
	);
}

/** Under the title, once Create issue was pressed without one: that one is needed, in red. */
function Untitled({ shown }: { shown: boolean }) {
	if (!shown) return null;
	return (
		<p role="alert" className="-mt-2 text-body-sm text-error">
			Give the issue a title.
		</p>
	);
}

/**
 * Makes the issue `draft` says, its title trimmed, and answers its number: 42 for "#42"; null
 * when the app refused, which a toast says.
 */
async function madeNumber(draft: Draft): Promise<number | null> {
	const result = await safe(() => api.addIssue({ ...draft, title: draft.title.trim() }));
	if (result.errored()) {
		toast(result.error().message);
		return null;
	}
	return result.unwrap().number;
}

/** The description as the field shows it: empty for none. */
function textOf(description: string | null): string {
	if (description === null) return "";
	return description;
}

/** What is typed as the description: none while it is blank. */
function descriptionOf(text: string): string | null {
	if (text.trim() === "") return null;
	return text;
}
