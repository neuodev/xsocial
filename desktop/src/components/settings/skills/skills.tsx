import { useState } from "react";

import { api, attempt } from "@/api";
import { FileDrop } from "@/components/content/refs/drop";
import { Adding } from "@/components/settings/skills/add";
import { type Opening, SkillDialog } from "@/components/settings/skills/dialog";
import { SkillList } from "@/components/settings/skills/list";
import { useCommand } from "@/hooks/command";

// The Skills page of Settings: the org's skills, what its agent and its writer follow for one
// kind of task, each a folder with a SKILL.md as Anthropic's skills are (src-tauri/src/skills/).
// Adding one comes first, then the org's, each opening its SKILL.md to read and edit in a dialog.
// A .zip, a .skill or a SKILL.md dropped (or pasted) anywhere on the page is added too.
//
//   Skills
//
//   Add a skill
//   ┌──────────────────────────────────────────────────────────────┐
//   │ From a file                                   (⇪ Choose file) │
//   │ .zip, .skill or SKILL.md; or drop one on this page.           │
//   ├──────────────────────────────────────────────────────────────┤
//   │ From GitHub                                                   │
//   │ [https://github.com/anthropics/skills/tree/main/…  ] (Import) │
//   ├──────────────────────────────────────────────────────────────┤
//   │ Write one                                           (Write)   │
//   └──────────────────────────────────────────────────────────────┘
//
//   The org's skills
//   ┌──────────────────────────────────────────────────────────────┐
//   │ 🎓 brand-carousel                                       [ ●]  │
//   │    Lays out a carousel in the org's brand. · GitHub · 48 KB   │
//   └──────────────────────────────────────────────────────────────┘
export function Skills() {
	const [skills] = useCommand(api.skills);
	const [opening, setOpening] = useState<Opening | null>(null);
	return (
		<FileDrop
			onFiles={addFiles}
			title="Drop to add as skills"
			note="A .zip or .skill of a skill's folder, or its SKILL.md"
		>
			<div className="flex flex-col gap-8">
				<Adding onWrite={() => setOpening({ kind: "new" })} />
				<SkillList skills={skills} onOpen={(name) => setOpening({ kind: "skill", name })} />
			</div>
			<SkillDialog opening={opening} onClose={() => setOpening(null)} />
		</FileDrop>
	);
}

// Adds each file dropped or pasted, in turn; one that makes no skill says why in a toast, and
// the rest are still added.
async function addFiles(files: File[]) {
	for (const file of files) {
		await attempt(() => api.addSkillBytes(file));
	}
}
