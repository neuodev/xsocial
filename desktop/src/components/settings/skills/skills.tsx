import { startTransition, useOptimistic, useState } from "react";

import { api, type Skill, toastFailure } from "@/api";
import { FileDrop } from "@/components/content/refs/drop";
import { Adding } from "@/components/settings/skills/add";
import { type Opening, SkillDialog } from "@/components/settings/skills/dialog";
import { type Enabling, SkillList } from "@/components/settings/skills/list";
import { type Loaded, useCommand } from "@/hooks/command";

/**
 * The Skills page of Settings: the org's skills, what its agent and its writer follow for one
 * kind of task, each a folder with a SKILL.md as Anthropic's skills are (src-tauri/src/skills/).
 * Adding one comes first, then the org's, each opening its SKILL.md to read and edit in a dialog.
 * A .zip, a .skill or a SKILL.md dropped (or pasted) anywhere on the page is added too.
 *
 *   Skills
 *
 *   Add a skill
 *   ┌──────────────────────────────────────────────────────────────┐
 *   │ From a file                                   (⇪ Choose file) │
 *   │ .zip, .skill or SKILL.md; or drop one on this page.           │
 *   ├──────────────────────────────────────────────────────────────┤
 *   │ From GitHub                                                   │
 *   │ [https://github.com/anthropics/skills/tree/main/…  ] (Import) │
 *   ├──────────────────────────────────────────────────────────────┤
 *   │ Write one                                           (Write)   │
 *   └──────────────────────────────────────────────────────────────┘
 *
 *   The org's skills
 *   ┌──────────────────────────────────────────────────────────────┐
 *   │ 🎓 brand-carousel                                       [ ●]  │
 *   │    Lays out a carousel in the org's brand. · GitHub · 48 KB   │
 *   └──────────────────────────────────────────────────────────────┘
 *
 * Turning a skill on or off, and removing it, are optimistic (AGENTS.md, React): its switch
 * turns, or it leaves the list, at once, held until the skills load again; a refusal toasts, and
 * the reload puts back what is true.
 * Adding one shows once the app answers: the skill's name and description are inside the file.
 */
export function Skills() {
	const [skills, reload] = useCommand(api.skills, "", { topics: ["skills"] });
	const [switchedOn, show] = useOptimistic(skills, enabledAs);
	const [shown, hide] = useOptimistic(switchedOn, withoutSkill);
	const [opening, setOpening] = useState<Opening | null>(null);

	/**
	 * Shows the skill turned on or off at once, asks the app, then holds it until the skills have
	 * loaded again.
	 */
	function enable(change: Enabling) {
		startTransition(async () => {
			show(change);
			await toastFailure(api.enableSkill(change));
			await reload();
		});
	}

	/**
	 * Closes the skill's dialog and takes it off the list at once, removes it, then holds that
	 * until the skills have loaded again; refused, a toast says why and the reload lists it again.
	 */
	function remove(name: string) {
		startTransition(async () => {
			hide(name);
			setOpening(null);
			await toastFailure(api.removeSkill(name));
			await reload();
		});
	}

	return (
		<FileDrop
			onFiles={addFiles}
			title="Drop to add as skills"
			note="A .zip or .skill of a skill's folder, or its SKILL.md"
		>
			<div className="flex flex-col gap-8">
				<Adding onWrite={() => setOpening({ kind: "new" })} />
				<SkillList
					skills={shown}
					onOpen={(name) => setOpening({ kind: "skill", name })}
					onEnable={enable}
				/>
			</div>
			<SkillDialog opening={opening} onClose={() => setOpening(null)} onRemove={remove} />
		</FileDrop>
	);
}

/**
 * The skills as they show once the one named is turned on or off, before the app answers; the
 * others as they are, and nothing while they load. Applied again to a fresh answer, it gives the
 * same: idempotent.
 *
 * | skills (enabled)    | change                    | after                |
 * | ------------------- | ------------------------- | -------------------- |
 * | brand on, recap off | { recap, enabled: true }  | brand on, recap on   |
 * | brand on, recap off | { brand, enabled: false } | brand off, recap off |
 */
function enabledAs(skills: Loaded<Skill[]>, change: Enabling): Loaded<Skill[]> {
	if (skills.state !== "ready") return skills;
	return { state: "ready", data: skills.data.map((skill) => switched(skill, change)) };
}

/**
 * The skills but the one named `removed`; nothing while they load.
 *
 *   [brand, recap] without recap → [brand]
 */
function withoutSkill(skills: Loaded<Skill[]>, removed: string): Loaded<Skill[]> {
	if (skills.state !== "ready") return skills;
	return { state: "ready", data: skills.data.filter((skill) => skill.name !== removed) };
}

/** One skill after the change: turned on or off if it is the one named, else as it was. */
function switched(skill: Skill, change: Enabling): Skill {
	if (skill.name !== change.name) return skill;
	return { ...skill, enabled: change.enabled };
}

/**
 * Adds each file dropped or pasted, in turn; one that makes no skill says why in a toast, and
 * the rest are still added.
 */
async function addFiles(files: File[]) {
	for (const file of files) {
		await toastFailure(api.addSkillBytes(file));
	}
}
