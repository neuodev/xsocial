import type { Message } from "@xsocial/common";
import { cx } from "class-variance-authority";
import { ChevronDown, Shrink } from "lucide-react";
import { useState } from "react";

import { toastFailure, useSource } from "@/agent/source";
import { tokensOf } from "@/agent/tokens";
import { Markdown } from "@/markdown";

// The chat compacted (`/compact`), Zed-style in Linear's quiet look: a hairline across the chat,
// and in its middle what happened and how much room it made, in the muted grey, filling softly
// on hover. Pressed, it opens to the summary the agent goes on from in place of the chat before
// it, on a soft grey block, scrolling past a screen's worth; pressed again, it closes.
//
//   ───────────  ⇲ Chat compacted · 26.7k → 6.8k tokens ⌄  ───────────
//   ┌──────────────────────────────────────────────────────────────────┐
//   │ 1. Primary request: list the leads who posted today …            │  ← opened
//   └──────────────────────────────────────────────────────────────────┘
export function Compaction({ message }: { message: Message }) {
	const [open, setOpen] = useState(false);
	return (
		<div className="flex flex-col gap-2">
			<div className="flex items-center gap-3">
				<span aria-hidden="true" className="h-px flex-1 bg-hairline" />
				<button
					type="button"
					aria-expanded={open}
					className="flex h-7 shrink-0 cursor-pointer items-center gap-1.5 rounded-sm px-2.5 text-body-sm text-mute transition-colors hover:bg-hairline-soft hover:text-ink focus-visible:outline-2 focus-visible:outline-link"
					onClick={() => setOpen(!open)}
				>
					<Shrink aria-hidden="true" className="size-3.5" />
					Chat compacted
					<Freed compacted={message.compacted} />
					<ChevronDown
						aria-hidden="true"
						className={cx("size-3.5 transition-transform", { "rotate-180": open })}
					/>
				</button>
				<span aria-hidden="true" className="h-px flex-1 bg-hairline" />
			</div>
			<Summary open={open} text={message.text} />
		</div>
	);
}

// How much room it made: "· 26.7k → 6.8k tokens", fainter than what it says.
function Freed({ compacted }: { compacted: Message["compacted"] }) {
	if (compacted === null) return null;
	return (
		<span className="text-faint tabular-nums">
			· {tokensOf(compacted.before)} → {tokensOf(compacted.after)} tokens
		</span>
	);
}

// The summary, as formatted Markdown, once the divider is opened.
function Summary({ open, text }: { open: boolean; text: string }) {
	const source = useSource();
	if (!open) return null;
	return (
		<div className="max-h-96 overflow-auto rounded-md bg-hairline-soft px-4 py-3 text-body-sm">
			<Markdown text={text} openLink={(url) => toastFailure(source, source.openLink(url))} />
		</div>
	);
}
