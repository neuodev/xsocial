import { TextEditor } from "@xsocial/ui";
import { useRef } from "react";

import { useAutosave } from "@/hooks/autosave";
import type { LiveText } from "@/live/text";

// An item's line written live (live/text.ts): an issue's title, a project's name or summary,
// edited where it shows, everyone with the item open typing in it at once, each one's caret in
// the others'. Saved a moment after each pause (autosave.ts), as the item's text is; Enter
// leaves it. A line that must say something (a title) isn't saved emptied: left empty, it is
// back to what was saved, for everyone.
//
//   #42 Collect assessments|          ← Jane's caret
//   #42 Collect| assessments          ← in Omar's window, "jane" over it
export function LiveLine({
	id,
	text,
	value,
	label,
	placeholder,
	required,
	save,
	className,
}: {
	// The item's id, for the save waiting to go out with it (`useAutosave`).
	id: string;
	text: LiveText;
	// The line as saved.
	value: string;
	label: string;
	placeholder?: string;
	// Whether it must say something: a title, a name; not a summary.
	required: boolean;
	save: (line: string) => Promise<unknown>;
	className: string;
}) {
	// What the line holds now, as the editor last said; null until it says.
	const now = useRef<string | null>(null);
	const write = useAutosave(async (line: string) => {
		if (required && line.trim() === "") return;
		text.saving(line);
		await save(line);
	}, id);
	return (
		<TextEditor
			value={value}
			shared={text.shared}
			onChange={(line) => {
				now.current = line;
				text.wrote(line);
				write(line);
			}}
			onSubmit={blurActive}
			onBlur={() => {
				if (required && emptied(text, now.current, value)) text.put(value);
			}}
			label={label}
			placeholder={placeholder}
			format="line"
			className={className}
		/>
	);
}

// Whether the shared line was left empty (`now`, what it holds, blank) with a saved one to put
// back. A field of its own (no room) shows what was saved again as it is left (field.tsx).
function emptied(text: LiveText, now: string | null, value: string): boolean {
	if (text.shared === undefined || now === null) return false;
	return now.trim() === "" && value !== "";
}

// Leaves the line.
function blurActive() {
	const active = document.activeElement;
	if (active instanceof HTMLElement) active.blur();
}
