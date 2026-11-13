import { Button, Dialog, IconButton, Skeleton, useLatest } from "@xsocial/ui";
import { FileText, Save, Trash2 } from "lucide-react";
import { type FormEvent, type ReactNode, useEffect, useRef, useState } from "react";

import { api, type OpenedSkill, type Skill, type SkillFile, toastFailure } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { SOURCE_NAMES } from "@/components/settings/skills/list";
import { fileSize } from "@/format";
import { useCommand } from "@/hooks/command";
import { useLive } from "@/live/item";
import { fillPlain, type LivePlain, useLivePlain } from "@/live/plain";

/** What the dialog opens on: a new skill, written from a template, or one of the org's, by name. */
export type Opening =
	| { kind: "new" }
	| {
			kind: "skill";
			/** The skill's name, as its SKILL.md gives it: "brand-carousel". */
			name: string;
	  };

/**
 * A new skill's SKILL.md before it is written: the frontmatter the spec asks for (a name of
 * lower-case letters, digits and hyphens; what it does and when to use it), then its steps.
 */
const TEMPLATE = `---
name: my-skill
description: What it does, and when to use it.
---

# My skill

1. The first step.
`;

/**
 * A skill in a dialog over the page: its SKILL.md, whole, to read and edit (saving it is a new
 * version; a new name in it renames the skill), its other files, and removing it. A new skill
 * opens on the template, and saving adds it. Closed (`onClose`) once saved; removed (`onRemove`),
 * it closes at once, the skill leaving the list (skills.tsx).
 *
 *   brand-carousel                                                 [×]
 *   From GitHub · github.com/anthropics/skills/tree/main/…
 *   ┌──────────────────────────────────────────────────────────────┐
 *   │ ---                                                          │
 *   │ name: brand-carousel                                         │
 *   │ description: Lays out a carousel …                           │
 *   └──────────────────────────────────────────────────────────────┘
 *   Files
 *   📄 scripts/layout.py · 2 KB · script
 *   [🗑]                                                    (💾 Save)
 */
export function SkillDialog({
	opening,
	onClose,
	onRemove,
}: {
	/** What the dialog shows; null while it is closed. */
	opening: Opening | null;
	/** Closes the dialog. */
	onClose: () => void;
	/** Removes the skill named, closing the dialog. */
	onRemove: (name: string) => void;
}) {
	return (
		<Dialog
			open={opening !== null}
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
			title={titleOf(opening)}
		>
			<Opened opening={opening} onClose={onClose} onRemove={onRemove} />
		</Dialog>
	);
}

/** What the dialog does once done: closes, or removes the skill named. */
type Closing = {
	/** Closes the dialog. */
	onClose: () => void;
	/** Removes the skill named, closing the dialog. */
	onRemove: (name: string) => void;
};

/** The dialog's title: the skill's name, or "New skill". */
function titleOf(opening: Opening | null): string {
	if (opening?.kind === "skill") return opening.name;
	return "New skill";
}

/** What the dialog holds: the template's editor for a new skill, the skill named otherwise. */
function Opened({ opening, onClose, onRemove }: { opening: Opening | null } & Closing) {
	if (opening === null) return null;
	if (opening.kind === "new") {
		return <Editor initial={TEMPLATE} onSave={api.writeSkill} onSaved={onClose} />;
	}
	return <Existing name={opening.name} onClose={onClose} onRemove={onRemove} />;
}

/**
 * One of the org's skills, loaded at its latest version: its skeleton meanwhile, a note when it
 * could not be loaded (its toast says why).
 */
function Existing({ name, onClose, onRemove }: { name: string } & Closing) {
	const [opened] = useCommand(() => api.skill(name), name);
	if (opened.state === "loading") {
		return <Skeleton className="h-96 w-full rounded-sm" label={`Loading ${name}`} />;
	}
	if (opened.state === "failed") return <Unavailable what={name} />;
	return <Shown opened={opened.data} onClose={onClose} onRemove={onRemove} />;
}

/**
 * A skill loaded: where it came from, then its SKILL.md to edit, its files and its remove button.
 * Its SKILL.md is written live by everyone with it open (live/plain.ts); saved by whoever
 * presses Save, as everyone then sees it. Claude's edit, read again, comes into it.
 */
function Shown({ opened, onClose, onRemove }: { opened: OpenedSkill } & Closing) {
	const name = opened.skill.name;

	/** The skill's room, started from the SKILL.md loaded, and its text to edit live. */
	const live = useLive({ kind: "skill", id: opened.skill.id }, (doc) =>
		fillPlain(doc, opened.text),
	);
	const plain = useLivePlain(live);
	useOutside(plain, opened.text);

	const remove = () => onRemove(name);
	return (
		<div className="flex flex-col gap-4">
			<Origin skill={opened.skill} />
			<Editor
				initial={opened.text}
				plain={plain}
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

/**
 * The skill read again with a new SKILL.md (Claude's edit, or a member's save): given to the
 * room, whose keeper takes in one no window of it saved. Only as the text read changes, never as
 * the skill first shows: what it opened with is the room's start, not an edit.
 */
function useOutside(plain: LivePlain | null, text: string) {
	const latest = useLatest(plain);
	const read = useRef(text);
	useEffect(() => {
		/** The same text as last read: nothing new to give the room. */
		if (text === read.current) return;
		read.current = text;
		latest.current?.outside(text);
	}, [text, latest]);
}

/**
 * Where a skill came from: "From GitHub · github.com/anthropics/…", the address opening on
 * GitHub; "Uploaded"; "Written here".
 */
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
				onClick={() => toastFailure(api.openLink(url))}
			>
				{url.replace(/^https:\/\//, "")}
			</button>
		</p>
	);
}

/**
 * A SKILL.md to edit, and saving it with `onSave`; the save button waits on the answer, and is
 * shown disabled until the text changes. What a skill shows beside it (its files, `extra`) goes
 * under it, and its remove button (`remove`) at the foot, across from saving.
 *
 * Written live (`plain`, a saved skill's room), it shows the room's text, and what is typed goes
 * into it; its save is noted as the room's own. Without (a new skill, or the room not caught up),
 * the text is its own.
 */
function Editor({
	initial,
	plain = null,
	onSave,
	onSaved,
	extra,
	remove,
}: {
	/** The SKILL.md it opens on: the skill's, or the template. */
	initial: string;
	/** The room's text, written live; null (or none) to keep the text its own. */
	plain?: LivePlain | null;
	/** Asks the app to save the text. */
	onSave: (text: string) => Promise<unknown>;
	/** Called once the app saved it: closes the dialog. */
	onSaved: () => void;
	/** What goes under the text: the skill's files. */
	extra?: ReactNode;
	/** The remove button, at the foot across from saving. */
	remove?: ReactNode;
}) {
	const [own, setOwn] = useState(initial);
	const [saving, setSaving] = useState(false);
	const text = shownOf(plain, own);

	/** Saves the text, Save busy until the app answers; saved, the dialog closes. */
	async function save(event: FormEvent) {
		event.preventDefault();
		setSaving(true);
		plain?.saving(text);
		const saved = await toastFailure(onSave(text));
		setSaving(false);
		if (saved) onSaved();
	}

	return (
		<form onSubmit={save} className="flex flex-col gap-4">
			<textarea
				ref={plain?.field}
				aria-label="SKILL.md"
				value={text}
				spellCheck={false}
				onChange={(event) => writeText(plain, setOwn, event.currentTarget.value)}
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

/** The text the editor shows: the room's, written live; its own otherwise. */
function shownOf(plain: LivePlain | null, own: string): string {
	if (plain === null) return own;
	return plain.text;
}

/** Writes what was typed into the room's text when written live, else into the editor's own. */
function writeText(plain: LivePlain | null, setOwn: (text: string) => void, text: string) {
	if (plain === null) setOwn(text);
	else plain.write(text);
}

/** A skill's files besides its SKILL.md, by path; none, no list. */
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

/** "📄 scripts/layout.py · 2 KB · script": a file that may run as a program, marked so. */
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

/** "· script" after a file that may run as a program; nothing after the others. */
function Runs({ file }: { file: SkillFile }) {
	if (!file.executable) return null;
	return <span className="shrink-0 text-body-sm text-mute">· script</span>;
}
