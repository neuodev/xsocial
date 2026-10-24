import { FilePlus } from "lucide-react";
import { type DragEvent, type ReactNode, useEffect, useRef, useState } from "react";

// A page as a drop zone for files of any kind (an image, a video, a PDF…): Refs, a draft. Drag
// files over it and the page says what it does with them (`title`, `note`); drop, and they are
// handed to `onFiles`. A paste of files while no text field has the focus does the same. A drag
// of anything but files (a link, a selection) is left alone.
//
//   ┌ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ┐
//           📄  Drop to save as refs
//      Files are kept in your library too
//   └ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ┘
export function FileDrop({
	onFiles,
	title,
	note,
	children,
}: {
	onFiles: (files: File[]) => void;
	title: string;
	note: string;
	children: ReactNode;
}) {
	const [over, setOver] = useState(false);
	// How deep the drag is among the zone's elements: entering a row inside it fires another
	// "enter" before the zone's own "leave", so it has left only once the count is back to 0.
	const depth = useRef(0);
	usePastedFiles(onFiles);

	function enter(event: DragEvent) {
		if (!carriesFiles(event.dataTransfer.types)) return;
		event.preventDefault();
		depth.current += 1;
		setOver(true);
	}

	function hover(event: DragEvent) {
		if (!carriesFiles(event.dataTransfer.types)) return;
		event.preventDefault();
		event.dataTransfer.dropEffect = "copy";
	}

	function leave(event: DragEvent) {
		if (!carriesFiles(event.dataTransfer.types)) return;
		depth.current = Math.max(0, depth.current - 1);
		if (depth.current === 0) setOver(false);
	}

	function drop(event: DragEvent) {
		if (!carriesFiles(event.dataTransfer.types)) return;
		event.preventDefault();
		depth.current = 0;
		setOver(false);
		const files = Array.from(event.dataTransfer.files);
		if (files.length > 0) onFiles(files);
	}

	return (
		// biome-ignore lint/a11y/noStaticElementInteractions: a drop zone for the mouse; files are also pasted
		<div
			onDragEnter={enter}
			onDragOver={hover}
			onDragLeave={leave}
			onDrop={drop}
			className="relative flex min-h-full flex-col"
		>
			{children}
			<Over over={over} title={title} note={note} />
		</div>
	);
}

// What the zone says while files are dragged over it, over the page, which still shows under it.
function Over({ over, title, note }: { over: boolean; title: string; note: string }) {
	if (!over) return null;
	return (
		<div
			aria-hidden="true"
			className="pointer-events-none absolute inset-3 z-20 flex flex-col items-center justify-center gap-1 rounded-md border border-mute border-dashed bg-canvas/90"
		>
			<FilePlus className="mb-1 size-5 text-mute" />
			<p className="text-label-sm text-ink">{title}</p>
			<p className="text-body-sm text-mute">{note}</p>
		</div>
	);
}

// Takes the files pasted while no text field has the focus (a text field takes a paste itself,
// a file as text or not at all), as dropped ones are.
function usePastedFiles(onFiles: (files: File[]) => void) {
	useEffect(() => {
		function paste(event: ClipboardEvent) {
			if (typing(event.target) || event.clipboardData === null) return;
			const files = Array.from(event.clipboardData.files);
			if (files.length === 0) return;
			event.preventDefault();
			onFiles(files);
		}
		document.addEventListener("paste", paste);
		return () => document.removeEventListener("paste", paste);
	}, [onFiles]);
}

// Whether a drag carries files, by the types it says it holds, before it is dropped: a file
// dragged from the Finder says "Files"; a link or a selection doesn't.
//
// | types                           | files |
// | ------------------------------- | ----- |
// | ["Files"]                       | yes   |
// | ["text/uri-list", "text/plain"] | no    |
export function carriesFiles(types: readonly string[]): boolean {
	return types.includes("Files");
}

// Whether the focus is somewhere text is typed (a field, an editor), whose paste is its own.
function typing(target: EventTarget | null): boolean {
	if (!(target instanceof HTMLElement)) return false;
	return target.closest("input, textarea, [contenteditable='true']") !== null;
}
