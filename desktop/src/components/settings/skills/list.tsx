import { Skeleton, Switch } from "@xsocial/ui";
import { GraduationCap } from "lucide-react";

import type { Skill, SkillSource } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Block, Group } from "@/components/settings/card";
import { fileSize } from "@/format";
import type { Loaded } from "@/hooks/command";

// The org's skills, by name, each a row: its name (opening it, `onOpen`), what it does, where it
// came from, its size and whether it holds scripts, and whether the agent and the writer use it,
// switched at once (`onEnable`, optimistic in skills.tsx).
//
//   🎓 brand-carousel                                             [ ●]
//      Lays out a carousel in the org's brand. · GitHub · 48 KB · with scripts
export function SkillList({
	skills,
	onOpen,
	onEnable,
}: {
	skills: Loaded<Skill[]>;
	onOpen: (name: string) => void;
	onEnable: (change: Enabling) => void;
}) {
	return (
		<Group
			title="The org's skills"
			help="The agent and the writer read each skill's description, and follow the skill when a task matches it. The agent runs a skill's scripts in a sandbox on macOS and Linux: they write only to the chat's own folder and reach no network. A skill turned off is kept, and not used."
		>
			<Block>
				<SkillRows skills={skills} onOpen={onOpen} onEnable={onEnable} />
			</Block>
		</Group>
	);
}

// A skill, by name, turned on or off: what `api.enableSkill` takes.
export type Enabling = { name: string; enabled: boolean };

// What a skill's row does: open it, or turn it on or off.
type Acting = { onOpen: (name: string) => void; onEnable: (change: Enabling) => void };

function SkillRows({ skills, onOpen, onEnable }: { skills: Loaded<Skill[]> } & Acting) {
	if (skills.state === "loading") {
		return <Skeleton className="h-24 w-full" label="Loading the org's skills" />;
	}
	if (skills.state === "failed") return <Unavailable what="the org's skills" />;
	if (skills.data.length === 0) {
		return (
			<p className="text-body-sm text-mute">
				No skill yet: add one above, such as one of Anthropic's from GitHub.
			</p>
		);
	}
	return (
		<ul className="divide-y divide-hairline-soft rounded-sm border border-hairline">
			{skills.data.map((skill) => (
				<SkillRow key={skill.id} skill={skill} onOpen={onOpen} onEnable={onEnable} />
			))}
		</ul>
	);
}

function SkillRow({ skill, onOpen, onEnable }: { skill: Skill } & Acting) {
	return (
		<li className="flex items-center gap-3 px-3 py-2">
			<GraduationCap className="size-4 shrink-0 text-mute" aria-hidden="true" />
			<div className="min-w-0 flex-1">
				<button
					type="button"
					className="max-w-full cursor-pointer truncate text-start text-label-sm text-ink hover:text-link hover:underline"
					onClick={() => onOpen(skill.name)}
				>
					{skill.name}
				</button>
				<div className="truncate text-body-sm text-mute" title={skill.description}>
					<bdi>{skill.description}</bdi> · {SOURCE_NAMES[skill.source]} · {fileSize(skill.bytes)}
					<Scripts skill={skill} />
				</div>
			</div>
			<Switch
				checked={skill.enabled}
				label={`Use ${skill.name}`}
				onChange={(enabled) => onEnable({ name: skill.name, enabled })}
			/>
		</li>
	);
}

// " · with scripts", after a skill's size, for one whose scripts the agent may run.
function Scripts({ skill }: { skill: Skill }) {
	if (!skill.scripts) return null;
	return <span> · with scripts</span>;
}

// How a skill's source reads in its row.
export const SOURCE_NAMES: Record<SkillSource, string> = {
	upload: "Uploaded",
	github: "GitHub",
	written: "Written here",
};
