import { Button, Dialog, IconButton, Skeleton } from "@xsocial/ui";
import { FileText, Save, Trash2 } from "lucide-react";
import { type FormEvent, type ReactNode, useState } from "react";

import { api, attempt, type OpenedSkill, type Skill, type SkillFile } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { SOURCE_NAMES } from "@/components/settings/skills/list";
import { fileSize } from "@/format";
import { useCommand } from "@/hooks/command";

// What the dialog opens on: a new skill, written from a template, or one of the org's, by name.
export type Opening = { kind: "new" } | { kind: "skill"; name: string };

// A new skill's SKILL.md before it is written: the frontmatter the spec asks for (a name of
// lower-case letters, digits and hyphens; what it does and when to use it), then its steps.
const TEMPLATE = `---
name: my-skill
description: What it does, and when to use it.
---

# My skill

1. The first step.
`;

// A skill in a dialog over the page: its SKILL.md, whole, to read and edit (saving it is a new
// version; a new name in it renames the skill), its other files, and removing it. A new skill
// opens on the template, and saving adds it. Closed (`onClose`) once saved or removed.
//
//   brand-carousel                                                 [×]
//   From GitHub · github.com/anthropics/skills/tree/main/…
//   ┌──────────────────────────────────────────────────────────────┐
//   │ ---                                                          │
//   │ name: brand-carousel                                         │
//   │ description: Lays out a carousel …                           │
//   └──────────────────────────────────────────────────────────────┘
//   Files
//   📄 scripts/layout.py · 2 KB · script
//   [🗑]                                                    (💾 Save)
export function SkillDialog({
	opening,
	onClose,
}: {
	opening: Opening | null;
	onClose: () => void;
}) {
	return (
		<Dialog
			open={opening !== null}
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
			title={titleOf(opening)}
		>
			<Opened opening={opening} onClose={onClose} />
		</Dialog>
	);
}

// The dialog's title: the skill's name, or "New skill".
function titleOf(opening: Opening | null): string {
	if (opening?.kind === "skill") return opening.name;
	return "New skill";
}

function Opened({ opening, onClose }: { opening: Opening | null; onClose: () => void }) {
	if (opening === null) return null;
	if (opening.kind === "new") {
		return <Editor initial={TEMPLATE} onSave={api.writeSkill} onSaved={onClose} />;
	}
	return <Existing name={opening.name} onClose={onClose} />;
}

// One of the org's skills, loaded at its latest version: its skeleton meanwhile, a note when it
// could not be loaded (its toast says why).
function Existing({ name, onClose }: { name: string; onClose: () => void }) {
	const [opened] = useCommand(() => api.skill(name), name);
	if (opened.state === "loading") {
		return <Skeleton className="h-96 w-full rounded-sm" label={`Loading ${name}`} />;
	}
	if (opened.state === "failed") return <Unavailable what={name} />;
	return <Shown opened={opened.data} onClose={onClose} />;
}

// A skill loaded: where it came from, then its SKILL.md to edit, its files and its remove button.
function Shown({ opened, onClose }: { opened: OpenedSkill; onClose: () => void }) {
	const name = opened.skill.name;
	async function remove() {
		if (await attempt(() => api.removeSkill(name))) onClose();
	}
	return (
		<div className="flex flex-col gap-4">
			<Origin skill={opened.skill} />
			<Editor
				initial={opened.text}
				onSave={(text) => api.editSkill({ name, text })}
				onSaved={onClose}
				extra={<Files files={opened.files} />}
				remove={
					<IconButton
						label="Remove this skill"
						hint="For the whole org, its files with it"
						icon={<Trash2 aria-hidden="true" />}
						onClick={remove}
					/>
				}
			/>
		</div>
	);
}

// Where a skill came from: "From GitHub · github.com/anthropics/…", the address opening on
// GitHub; "Uploaded"; "Written here".
function Origin({ skill }: { skill: Skill }) {
	const url = skill.sourceUrl;
	if (url === null) return <p className="text-body-sm text-mute">{SOURCE_NAMES[skill.source]}</p>;
	return (
		<p className="truncate text-body-sm text-mute">
			From {SOURCE_NAMES[skill.source]} ·{" "}
			<button
				type="button"
				title={url}
				className="cursor-pointer hover:text-link hover:underline"
				onClick={() => attempt(() => api.openLink(url))}
			>
				{url.replace(/^https:\/\//, "")}
			</button>
		</p>
	);
}

// A SKILL.md to edit, and saving it with `onSave`; the save button waits on the answer, and is
// shown disabled until the text changes. What a skill shows beside it (its files, `extra`) goes
// under it, and its remove button (`remove`) at the foot, across from saving.
function Editor({
	initial,
	onSave,
	onSaved,
	extra,
	remove,
}: {
	initial: string;
	onSave: (text: string) => Promise<unknown>;
	onSaved: () => void;
	extra?: ReactNode;
	remove?: ReactNode;
}) {
	const [text, setText] = useState(initial);
	const [saving, setSaving] = useState(false);

	async function save(event: FormEvent) {
		event.preventDefault();
		setSaving(true);
		const saved = await attempt(() => onSave(text));
		setSaving(false);
		if (saved) onSaved();
	}

	return (
		<form onSubmit={save} className="flex flex-col gap-4">
			<textarea
				aria-label="SKILL.md"
				value={text}
				spellCheck={false}
				onChange={(event) => setText(event.currentTarget.value)}
				className="min-h-96 w-full resize-y rounded-sm border border-hairline bg-canvas-elevated p-3 font-mono text-body-md text-ink"
			/>
			{extra}
			<div className="flex items-center justify-between gap-3">
				<div>{remove}</div>
				<Button
					variant="primary"
					type="submit"
					icon={<Save aria-hidden="true" />}
					busy={saving}
					disabled={text === initial}
				>
					Save
				</Button>
			</div>
		</form>
	);
}

// A skill's files besides its SKILL.md, by path; none, no list.
function Files({ files }: { files: SkillFile[] }) {
	const others = files.filter((file) => file.path !== "SKILL.md");
	if (others.length === 0) return null;
	return (
		<section className="flex flex-col gap-2">
			<h3 className="text-label-sm text-ink">Files</h3>
			<ul className="divide-y divide-hairline-soft rounded-sm border border-hairline">
				{others.map((file) => (
					<FileRow key={file.path} file={file} />
				))}
			</ul>
		</section>
	);
}

// "📄 scripts/layout.py · 2 KB · script": a file that may run as a program, marked so.
function FileRow({ file }: { file: SkillFile }) {
	return (
		<li className="flex items-center gap-3 px-3 py-2">
			<FileText className="size-4 shrink-0 text-mute" aria-hidden="true" />
			<span className="min-w-0 flex-1 truncate font-mono text-body-sm text-ink">{file.path}</span>
			<span className="shrink-0 text-body-sm text-mute">{fileSize(file.bytes)}</span>
			<Runs file={file} />
		</li>
	);
}

function Runs({ file }: { file: SkillFile }) {
	if (!file.executable) return null;
	return <span className="shrink-0 text-body-sm text-mute">· script</span>;
}
