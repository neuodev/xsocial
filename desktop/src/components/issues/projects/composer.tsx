import { type ProjectId, safe } from "@xsocial/common";
import { Button, Dialog, TextEditor } from "@xsocial/ui";
import { Plus } from "lucide-react";
import { useState } from "react";

import { api, type NewProject } from "@/api";
import type { Team } from "@/components/issues/people";
import {
	AssigneePicker,
	DAYS,
	DayPicker,
	PriorityPicker,
	ProjectStatusPicker,
} from "@/components/issues/pickers";
import { toast } from "@/toasts";

// Linear's New project: a name, a summary, and its properties as chips (status, priority, lead,
// start and target), then "Create project", the dialog's one primary action, which ⌘↵ in the
// name presses too. Made, it opens on its page (`onCreated`).
//
//   ┌ New project ─────────────────────────────────────── [×] ┐
//   │ Project name                                            │
//   │ Add a short summary…                                    │
//   │ (○ Planned) (--- No priority) (◯ Lead) (🗓 Start) (🗓 Target) │
//   │ ─────────────────────────────────────────────────────── │
//   │                                      (+ Create project) │
//   └─────────────────────────────────────────────────────────┘
//
// Mounted only while open, so each opening starts afresh.
export function ProjectComposer({
	open,
	team,
	today,
	onClose,
	onCreated,
}: {
	open: boolean;
	team: Team;
	today: Date;
	onClose: () => void;
	onCreated: (id: ProjectId) => void;
}) {
	if (!open) return null;
	return (
		<Dialog
			open
			onOpenChange={(next) => {
				if (!next) onClose();
			}}
			title="New project"
			size="medium"
		>
			<Form team={team} today={today} onCreated={onCreated} />
		</Dialog>
	);
}

function Form({
	team,
	today,
	onCreated,
}: {
	team: Team;
	today: Date;
	onCreated: (id: ProjectId) => void;
}) {
	const [draft, setDraft] = useState<NewProject>({
		name: "",
		summary: null,
		status: "planned",
		priority: "none",
		leadId: null,
		startOn: null,
		targetOn: null,
	});
	const [busy, setBusy] = useState(false);
	const change = (part: Partial<NewProject>) => setDraft((before) => ({ ...before, ...part }));
	const ready = draft.name.trim() !== "";

	// Makes it and opens it; a refusal (a name taken, an end before the start) said in a toast.
	async function create() {
		if (!ready || busy) return;
		setBusy(true);
		const made = await safe(() => api.addProject({ ...draft, name: draft.name.trim() }));
		setBusy(false);
		const error = made.error();
		if (error) return toast(error.message);
		onCreated(made.unwrap().id);
	}

	return (
		<div className="flex flex-col gap-3">
			<TextEditor
				value={draft.name}
				onChange={(name) => change({ name })}
				label="Project name"
				placeholder="Project name"
				format="line"
				focusOnMount
				onSubmit={create}
				className="text-heading-md text-ink"
			/>
			<TextEditor
				value={textOf(draft.summary)}
				onChange={(text) => change({ summary: summaryOf(text) })}
				label="Summary"
				placeholder="Add a short summary…"
				format="line"
				onSubmit={create}
				className="text-body-md text-ink"
			/>
			<div className="flex flex-wrap items-center gap-1.5">
				<ProjectStatusPicker status={draft.status} onChange={(status) => change({ status })} />
				<PriorityPicker
					look="chip"
					priority={draft.priority}
					onChange={(priority) => change({ priority })}
				/>
				<AssigneePicker
					look="chip"
					kind="lead"
					assigneeId={draft.leadId}
					members={team.members}
					me={team.me}
					onChange={(leadId) => change({ leadId })}
				/>
				<DayPicker
					day={draft.startOn}
					today={today}
					what={DAYS.start}
					onChange={(startOn) => change({ startOn })}
				/>
				<DayPicker
					day={draft.targetOn}
					today={today}
					what={DAYS.target}
					onChange={(targetOn) => change({ targetOn })}
				/>
			</div>
			<div className="flex items-center justify-end border-hairline border-t pt-3">
				<Button
					variant="primary"
					icon={<Plus aria-hidden="true" />}
					busy={busy}
					disabled={!ready}
					onClick={create}
				>
					Create project
				</Button>
			</div>
		</div>
	);
}

// The summary as the field shows it: empty for none.
function textOf(summary: string | null): string {
	if (summary === null) return "";
	return summary;
}

// What is typed as the summary: none while it is blank.
function summaryOf(text: string): string | null {
	if (text.trim() === "") return null;
	return text;
}
