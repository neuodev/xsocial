import { type LucideIcon, Shrink } from "lucide-react";

import type { Choice } from "@/agent/choices";

// The commands "/" offers at the start of a message: Claude Code's own that a chat can use,
// sent as the message's text ("/compact"), which Claude Code runs instead of answering
// (desktop/src-tauri/src/agent.rs). Words after the name go with it: "/compact keep the
// leads' names" compacts keeping them.
export type Command = { name: string; title: string; icon: LucideIcon };

export const COMMANDS: readonly Command[] = [
	{ name: "compact", title: "Compact the chat", icon: Shrink },
];

// The commands whose name starts with what was typed after "/", for the menu; none once it is
// a command's whole name, so Enter then sends it rather than picking it again.
//
//   "" → compact; "comp" → compact; "compact" → none; "zz" → none
export function commandChoices(query: string): Choice[] {
	const typed = query.toLowerCase();
	if (COMMANDS.some((command) => command.name === typed)) return [];
	return COMMANDS.filter((command) => command.name.startsWith(typed)).map((command) => ({
		kind: "command",
		command,
		section: "Commands",
	}));
}

// What picking a command writes in place of the "/" and what was typed: its name, a space, for
// what it is to keep or the Enter that sends it.
//
//   compact → "/compact "
export function commandText(command: Command): string {
	return `/${command.name} `;
}
