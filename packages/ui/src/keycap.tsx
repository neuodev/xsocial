import type { ReactNode } from "react";

// A key, as a keycap: a hairline box round it, in the muted grey, at least as wide as it is tall
// (20px), so "J", "⌘" and "↵" are square and "Esc", "Ctrl" and "Tab" grow. For a shortcut beside
// what it does (a tooltip's, the spotlight's foot).
//
//   [⌘] [K]   [Esc]   [↑] [↓] to navigate
export function Keycap({ children }: { children: ReactNode }) {
	return (
		<kbd className="flex h-5 min-w-5 items-center justify-center rounded-sm border border-hairline px-1 font-sans text-body-sm text-mute">
			{children}
		</kbd>
	);
}
