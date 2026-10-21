import { cx } from "class-variance-authority";
import { useLayoutEffect, useRef, useState } from "react";

// Tailwind only generates classes it finds written out, so each clamp is spelled in full.
const CLAMPS = { 3: "line-clamp-3", 6: "line-clamp-6" } as const;

// Text that people wrote, in any language, cut to `lines` lines with a "Show more" to read it
// all. The toggle shows only when the text is actually cut, measured after layout: a short post
// gets none. `dir="auto"` lays each block out in its own direction (right to left for Arabic).
export function Clamped({
	text,
	lines,
	className,
}: {
	text: string;
	lines: keyof typeof CLAMPS;
	className: string;
}) {
	const ref = useRef<HTMLParagraphElement>(null);
	const [open, setOpen] = useState(false);
	const [cut, setCut] = useState(false);

	// Measured while clamped: taller content than box means lines were hidden. Kept once known,
	// so the toggle stays to close it again.
	useLayoutEffect(() => {
		const element = ref.current;
		if (element === null || open) return;
		setCut(element.scrollHeight > element.clientHeight + 1);
	}, [open]);

	// The wrapper takes the text's direction too, so the toggle sits under the text's start: the
	// right for Arabic, the left for English. Clamped until opened.
	return (
		<div dir="auto">
			<p
				ref={ref}
				dir="auto"
				className={cx("whitespace-pre-line", { [CLAMPS[lines]]: !open }, className)}
			>
				{text}
			</p>
			<Toggle cut={cut} open={open} onToggle={() => setOpen(!open)} />
		</div>
	);
}

function Toggle({ cut, open, onToggle }: { cut: boolean; open: boolean; onToggle: () => void }) {
	if (!cut) return null;
	const label = open ? "Show less" : "Show more";
	return (
		<button
			type="button"
			className="mt-1 text-body-sm text-link hover:text-link-deep"
			onClick={onToggle}
		>
			{label}
		</button>
	);
}
