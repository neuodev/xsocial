import { Button, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { api, attempt, type ImportanceLevels } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Card } from "@/components/settings/card";
import { type Loaded, useCommand } from "@/hooks/command";

// What each level of importance means, which Xsocial ranks every new post and comment by, with
// its suggestion: one box per level, saved together. Medium needs no description: what fits
// neither high nor low is medium anyway.
//
//   Importance
//   High    [A lead announcing a new role, funding or a launch.]
//   Medium  [optional]
//   Low     [Job posts, hiring announcements and event promotions.]
//                                                       [Save] [Cancel]
export function Importance() {
	const [levels] = useCommand(api.importanceLevels);
	return (
		<Card
			title="Importance"
			help="Xsocial ranks every new post and comment high, medium or low by what you write here, and lists the most important first. Say what makes one matter, or not; whatever fits neither high nor low is medium."
			keywords={["rank", "ranking", "high", "medium", "low", "priority"]}
		>
			<ImportanceBody levels={levels} />
		</Card>
	);
}

function ImportanceBody({ levels }: { levels: Loaded<ImportanceLevels> }) {
	if (levels.state === "loading") {
		return <Skeleton className="h-48 w-full" label="Loading the importance levels" />;
	}
	if (levels.state === "failed") return <Unavailable what="the importance levels" />;
	return <ImportanceForm saved={levels.data} />;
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

// The three boxes, saved with Save; Cancel goes back to what is saved.
function ImportanceForm({ saved }: { saved: ImportanceLevels }) {
	// The user's edit; null while they have not changed what is saved.
	const [draft, setDraft] = useState<ImportanceLevels | null>(null);
	const shown = draft ?? saved;
	const changed = draft !== null && !same(draft, saved);

	async function save() {
		if (await attempt(() => api.setImportanceLevels(shown))) setDraft(null);
	}

	return (
		<div className="flex flex-col gap-3">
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
		</div>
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
		<label className="flex flex-col gap-1">
			<span className="text-label-sm text-ink">{label}</span>
			<textarea
				dir="auto"
				rows={2}
				value={boxed(value)}
				onChange={(event) => onChange(event.currentTarget.value)}
				placeholder={placeholder}
				className="rounded-sm border border-hairline bg-canvas-elevated p-3 text-body-md text-ink placeholder:text-faint"
			/>
		</label>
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
		<div className="flex gap-2">
			<Button variant="primary" onClick={onSave}>
				Save
			</Button>
			<Button variant="ghost" onClick={onCancel}>
				Cancel
			</Button>
		</div>
	);
}
