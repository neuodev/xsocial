import { safeAsync } from "@xsocial/common";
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

// Where a new issue starts: its status, priority and assignee, from the page and the group it is
// made in, the issue it is a step of and the project it is in (grouping.ts, `seedOf`).
export type Seed = {
	status: IssueStatus;
	priority: IssuePriority;
	assigneeId: string | null;
	parentId: string | null;
	projectId: string | null;
};

// Linear's New issue: a title, a description, and its properties as chips, then "Create issue",
// the dialog's one primary action, which ⌘↵ presses too; the issue made, it closes, saying so
// in a toast: "#42 created".
//
//   ┌ (Work) › New issue ──────────────────────────────── [×] ┐
//   │ Issue title                                             │
//   │ Add a description…                                      │
//   │ (○ Todo) (--- No priority) (◯ Assignee) (🏷) (🗓)       │
//   │                                         (+ Create issue)│
//   └─────────────────────────────────────────────────────────┘
//
// Mounted only while open (`seed` given), so each opening starts afresh from its seed.
export function Composer({
	seed,
	team,
	today,
	onClose,
}: {
	seed: Seed | null;
	team: Team;
	today: Date;
	onClose: () => void;
}) {
	if (seed === null) return null;
	return (
		<Dialog
			open
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
			context="Work"
			title={titleOf(seed)}
			size="medium"
		>
			<Form seed={seed} team={team} today={today} onClose={onClose} />
		</Dialog>
	);
}

// The dialog's title: "New sub-issue" for a step of another, else "New issue".
function titleOf(seed: Seed): string {
	if (seed.parentId !== null) return "New sub-issue";
	return "New issue";
}

// What is being written: the issue as it will be made.
type Draft = NewIssue;

function Form({
	seed,
	team,
	today,
	onClose,
}: {
	seed: Seed;
	team: Team;
	today: Date;
	onClose: () => void;
}) {
	const [draft, setDraft] = useState<Draft>({
		title: "",
		description: null,
		dueOn: null,
		labelIds: [],
		ideaIds: [],
		...seed,
	});
	const [busy, setBusy] = useState(false);
	// Pressed with no title: the title says it needs one, rather than the button being disabled
	// with no word why; typing clears it.
	const [untitled, setUntitled] = useState(false);
	const change = (part: Partial<Draft>) => setDraft((before) => ({ ...before, ...part }));

	// Makes it, says its number, and closes; with no title, says one is needed instead.
	async function create() {
		if (busy) return;
		if (draft.title.trim() === "") return setUntitled(true);
		setBusy(true);
		const made = await madeOrToast(draft);
		setBusy(false);
		if (made === null) return;
		toastDone(`#${made} created`);
		onClose();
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
				<Button variant="primary" icon={<Plus aria-hidden="true" />} busy={busy} onClick={create}>
					Create issue
				</Button>
			</div>
		</div>
	);
}

// Under the title, once Create issue was pressed without one: that one is needed, in red.
function Untitled({ shown }: { shown: boolean }) {
	if (!shown) return null;
	return (
		<p role="alert" className="-mt-2 text-body-sm text-error">
			Give the issue a title.
		</p>
	);
}

// The number of the issue made from `draft`; null when it failed, said in a toast.
async function madeOrToast(draft: Draft): Promise<number | null> {
	const result = await safeAsync(() => api.addIssue({ ...draft, title: draft.title.trim() }));
	const error = result.error();
	if (error) {
		toast(error.message);
		return null;
	}
	return result.unwrap().number;
}

// The description as the field shows it: empty for none.
function textOf(description: string | null): string {
	if (description === null) return "";
	return description;
}

// What is typed as the description: none while it is blank.
function descriptionOf(text: string): string | null {
	if (text.trim() === "") return null;
	return text;
}
