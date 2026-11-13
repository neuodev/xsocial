import { Button, Skeleton } from "@xsocial/ui";
import { startTransition, useOptimistic, useState } from "react";

import { api, type ImportanceLevels, toastFailure } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Block, Group } from "@/components/settings/card";
import { type Loaded, useCommand } from "@/hooks/command";

// What each level of importance means, which Xsocial ranks every new post and comment by, with
// its suggestion: one box per level, each a block of the group, saved together. Medium needs no
// description: what fits neither high nor low is medium anyway.
//
//   Importance
//   Xsocial ranks every new post and comment high, medium or low by what you write here…
//   ┌──────────────────────────────────────────────────────────────┐
//   │ High                                                          │
//   │ [A lead announcing a new role, funding or a launch.         ] │
//   ├──────────────────────────────────────────────────────────────┤
//   │ Medium                                                        │
//   │ [optional                                                    ] │
//   ├──────────────────────────────────────────────────────────────┤
//   │ Low                                                           │
//   │ [Job posts, hiring announcements and event promotions.      ] │
//   ├──────────────────────────────────────────────────────────────┤
//   │                                              (Save) (Cancel)  │
//   └──────────────────────────────────────────────────────────────┘
export function Importance() {
	const [levels, reload] = useCommand(api.importanceLevels);
	return (
		<Group
			title="Importance"
			help="Xsocial ranks every new post and comment high, medium or low by what you write here, and lists the most important first. Say what makes one matter, or not; whatever fits neither high nor low is medium."
		>
			<ImportanceBody levels={levels} reload={reload} />
		</Group>
	);
}

function ImportanceBody({
	levels,
	reload,
}: {
	levels: Loaded<ImportanceLevels>;
	reload: () => Promise<void>;
}) {
	if (levels.state === "loading") {
		return (
			<Block>
				<Skeleton className="h-48 w-full" label="Loading the importance levels" />
			</Block>
		);
	}
	if (levels.state === "failed") {
		return (
			<Block>
				<Unavailable what="the importance levels" />
			</Block>
		);
	}
	return <ImportanceForm loaded={levels.data} reload={reload} />;
}

type Level = keyof ImportanceLevels;

const LEVELS: { level: Level; label: string; placeholder: string }[] = [
	{
		level: "high",
		label: "High",
		placeholder: "A lead announcing a new role, funding or a launch, or asking for opinions.",
	},
	{
		level: "medium",
		label: "Medium",
		placeholder: "Optional: what fits neither high nor low is medium anyway.",
	},
	{
		level: "low",
		label: "Low",
		placeholder: "Job posts, hiring announcements and event promotions.",
	},
];

// The three boxes, each a block, saved with Save; Cancel goes back to what is saved. Saving is
// optimistic (AGENTS.md, React): the edit shows as saved at once, Save and Cancel gone, and holds
// until the levels load again; a refusal toasts, the reload puts back what was saved, and the
// edit comes back into the boxes to fix.
function ImportanceForm({
	loaded,
	reload,
}: {
	loaded: ImportanceLevels;
	reload: () => Promise<void>;
}) {
	const [saved, show] = useOptimistic(loaded);

	// The user's edit; null while they have not changed what is saved.
	const [draft, setDraft] = useState<ImportanceLevels | null>(null);
	const shown = draft ?? saved;
	const changed = draft !== null && !same(draft, saved);

	// Shows the edit as saved at once, asks the app, then holds it until the levels have loaded
	// again; refused, the edit goes back into the boxes.
	function save() {
		const edit = shown;
		startTransition(async () => {
			show(edit);
			setDraft(null);
			const accepted = await toastFailure(api.setImportanceLevels(edit));
			if (!accepted) setDraft(edit);
			await reload();
		});
	}

	return (
		<>
			{LEVELS.map((item) => (
				<LevelField
					key={item.level}
					label={item.label}
					placeholder={item.placeholder}
					value={shown[item.level]}
					onChange={(text) => setDraft({ ...shown, [item.level]: text })}
				/>
			))}
			<SaveActions changed={changed} onSave={save} onCancel={() => setDraft(null)} />
		</>
	);
}

// Whether an edit says what is saved, blanks and outer spaces aside, as the app trims them and
// clears a blank level.
//
//   { high: " A launch. ", medium: "", low: null } vs { high: "A launch.", medium: null, … } → true
function same(draft: ImportanceLevels, saved: ImportanceLevels): boolean {
	return LEVELS.every(({ level }) => text(draft[level]) === text(saved[level]));
}

function text(value: string | null): string {
	return boxed(value).trim();
}

// What a level's box shows: its description as typed, spaces kept, or nothing for one not
// described.
function boxed(value: string | null): string {
	if (value === null) return "";
	return value;
}

function LevelField({
	label,
	placeholder,
	value,
	onChange,
}: {
	label: string;
	placeholder: string;
	value: string | null;
	onChange: (value: string) => void;
}) {
	return (
		<Block label={label}>
			<textarea
				aria-label={label}
				dir="auto"
				rows={2}
				value={boxed(value)}
				onChange={(event) => onChange(event.currentTarget.value)}
				placeholder={placeholder}
				className="rounded-sm border border-hairline bg-canvas-elevated p-3 text-body-md text-ink placeholder:text-faint"
			/>
		</Block>
	);
}

function SaveActions({
	changed,
	onSave,
	onCancel,
}: {
	changed: boolean;
	onSave: () => void;
	onCancel: () => void;
}) {
	if (!changed) return null;
	return (
		<div className="flex justify-end gap-2 px-4 py-3">
			<Button variant="primary" onClick={onSave}>
				Save
			</Button>
			<Button variant="ghost" onClick={onCancel}>
				Cancel
			</Button>
		</div>
	);
}
