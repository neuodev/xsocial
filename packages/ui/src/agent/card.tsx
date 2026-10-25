import type { Attachment } from "@xsocial/common";
import { cva } from "class-variance-authority";
import { ArrowUpRight } from "lucide-react";

import { iconOf } from "@/agent/chip";
import { plainOf, titleOf } from "@/agent/reference";
import { useSource } from "@/agent/source";

// What a tool call made or read, as a card under it in the chat: the post the agent drafted, the
// idea it added. Drawn from the snapshot the call keeps (`Attachment`), so it shows the post as
// the agent left it, whatever became of it since. Its kind's icon and word ("Draft", "Idea"),
// its first line, the next two lines of it; pressed, it opens the post or the idea in the app
// (the source's `open`: the window's Content), an arrow at its corner saying so. Where the app
// can't open one (the extension's panel), it is the card alone.
//
//   ┌──────────────────────────────────────────┐
//   │ ✎ Draft                                ↗ │
//   │ Hiring is a team sport.                  │
//   │ And most teams play it alone, which is…  │
//   └──────────────────────────────────────────┘
export function AttachmentCard({ attachment }: { attachment: Attachment }) {
	const { open } = useSource();
	if (open === null) {
		return (
			<div className={card({ pressable: false })}>
				<CardBody attachment={attachment} />
			</div>
		);
	}
	return (
		<button
			type="button"
			aria-label={`Open ${kindOf(attachment).toLowerCase()}: ${linesOf(attachment).title}`}
			onClick={() => open(attachment)}
			className={card({ pressable: true })}
		>
			<CardBody attachment={attachment} />
		</button>
	);
}

// A card, raised a step off the chat; one that opens, washed on hover with its arrow inked.
const card = cva(
	"group flex w-full flex-col gap-1 rounded-md border border-hairline bg-canvas-elevated px-3 py-2.5 text-start",
	{
		variants: {
			pressable: {
				true: "cursor-pointer transition-colors hover:bg-hairline-soft focus-visible:outline-2 focus-visible:outline-link",
				false: "",
			},
		},
	},
);

function CardBody({ attachment }: { attachment: Attachment }) {
	const Icon = iconOf(attachment.kind);
	const { title, rest } = linesOf(attachment);
	return (
		<>
			<span className="flex items-center gap-1.5 text-body-sm text-mute">
				<Icon aria-hidden="true" className="size-3.5 shrink-0" />
				<span className="flex-1">{kindOf(attachment)}</span>
				<ArrowUpRight
					aria-hidden="true"
					className="size-3.5 shrink-0 text-faint group-hover:text-ink"
				/>
			</span>
			<span dir="auto" className="truncate text-label-sm text-ink">
				{title}
			</span>
			<Rest text={rest} />
		</>
	);
}

// What follows its first line, two lines of it; nothing when there is no more.
function Rest({ text }: { text: string }) {
	if (text === "") return null;
	return (
		<span dir="auto" className="line-clamp-2 text-body-sm text-body">
			{text}
		</span>
	);
}

// Where a post stood, in a word.
const STATUS_NAMES: Record<Extract<Attachment, { kind: "publication" }>["status"], string> = {
	draft: "Draft",
	scheduled: "Scheduled",
	pending: "Going out",
	processing: "Going out",
	published: "Published",
	"partially-published": "Partly published",
	failed: "Failed",
};

// What each of the other kinds is called on its card.
const KIND_NAMES = {
	lead: "Lead",
	asset: "Library file",
	channel: "Channel",
	member: "Member",
	setting: "Setting",
	strategy: "Strategy",
};

// "Idea"; a post by where it stood: "Draft", "Published"; any other by its kind: "Lead".
function kindOf(attachment: Attachment): string {
	if (attachment.kind === "idea") return "Idea";
	if (attachment.kind === "publication") return STATUS_NAMES[attachment.status];
	return KIND_NAMES[attachment.kind];
}

// Its first line, as its title, and the lines after it as one, read as plain text (an idea's
// markdown without its marks and files).
//
//   idea "# Why we hire slowly\n\nOne bad hire…" → "Why we hire slowly", "One bad hire…"
//   post ""                                       → "Untitled post", ""
export function linesOf(attachment: Attachment): { title: string; rest: string } {
	const text = textOf(attachment);
	const lines = text
		.split("\n")
		.map((line) => line.trim())
		.filter((line) => line !== "");
	const untitled = attachment.kind === "idea" ? "Untitled idea" : "Untitled post";
	return { title: titleOf(text, untitled), rest: lines.slice(1).join(" ") };
}

// The text it shows: an idea's read as plain text, a post's, any other's title.
function textOf(attachment: Attachment): string {
	if (attachment.kind === "idea") return plainOf(attachment.body);
	if (attachment.kind === "publication") return attachment.content;
	return attachment.title;
}
