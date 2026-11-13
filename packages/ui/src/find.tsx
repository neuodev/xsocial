import { Search } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { isMac, isShortcut } from "@/agent/shortcut";
import { useLatest } from "@/latest";

const MAC = isMac(navigator.userAgent);

// Linear's "Find in view…": a search over the list on screen, hidden until ⌘F (Ctrl+F off a Mac)
// asks for it, then shown in the panel's bar, focused, until Escape, or leaving it empty, puts it
// away. 32px high, rounded 8px (DESIGN.md's inputs), edged with the hairline, and with the accent
// while focused. ⌘F again while it shows focuses it again; the browser's own find never opens.
//
//   Leads                                   ╭ 🔍 Find in view… ╮  (+ Add leads)
//
// `text` and `onChange` are the search's, kept by the screen, so it stays while the field shows;
// Escape empties it as it closes.
export function Find({
	text,
	onChange,
	placeholder = "Find in view…",
}: {
	text: string;
	onChange: (text: string) => void;
	placeholder?: string;
}) {
	const [shown, setShown] = useState(false);
	const field = useRef<HTMLInputElement>(null);
	useFindShortcut(() => {
		setShown(true);
		field.current?.focus();
	});

	// Shown, it takes the focus at once.
	useEffect(() => {
		if (shown) field.current?.focus();
	}, [shown]);

	// Escape empties the search and puts the field away.
	function close() {
		onChange("");
		setShown(false);
	}

	if (!shown && text === "") return null;
	return (
		<div className="relative w-60">
			<Search
				aria-hidden="true"
				className="pointer-events-none absolute start-2.5 top-1/2 size-4 -translate-y-1/2 text-mute"
			/>
			<input
				ref={field}
				type="search"
				aria-label="Find in view"
				autoComplete="off"
				value={text}
				placeholder={placeholder}
				onChange={(event) => onChange(event.currentTarget.value)}
				onKeyDown={(event) => {
					if (event.key === "Escape") close();
				}}
				onBlur={() => {
					if (text === "") setShown(false);
				}}
				className="h-8 w-full rounded-card border border-hairline bg-transparent ps-8 pe-2 text-body-md text-ink placeholder:text-faint focus:border-accent focus:outline-none"
			/>
		</div>
	);
}

// Calls `onFind` on ⌘F (Ctrl+F off a Mac) wherever the focus is, and keeps the browser from
// opening its own find. Listened for once; the latest `onFind` is the one called.
function useFindShortcut(onFind: () => void) {
	const latest = useLatest(onFind);
	useEffect(() => {
		function keys(event: KeyboardEvent) {
			if (!isShortcut(event, MAC, "f")) return;
			event.preventDefault();
			latest.current();
		}
		window.addEventListener("keydown", keys);
		return () => window.removeEventListener("keydown", keys);
	}, [latest]);
}
