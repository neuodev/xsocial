import { type ChatView, type Message, type MessageImage, safe } from "@xsocial/common";
import { cva } from "class-variance-authority";
import { Inbox, ListTodo, type LucideIcon, NotebookPen, Paperclip } from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";

import type { AgentLayout } from "@/agent/agent";
import { clearText, insertReferences, MessageText, restoreText, useMessageBox } from "@/agent/box";
import { AttachmentCard } from "@/agent/card";
import { ReferenceChip } from "@/agent/chip";
import { choicesFor } from "@/agent/choices";
import { Compaction } from "@/agent/compaction";
import {
	type FileToSend,
	fileReference,
	filesTaken,
	type Held,
	readFile,
	sendingFiles,
	sentFileOf,
} from "@/agent/files";
import { useOpenedChat } from "@/agent/opened";
import { type Block, blocksOf, quoteSource } from "@/agent/quote";
import { attachmentsOf, mentionsOf, type Part, partsOf, type Reference } from "@/agent/reference";
import {
	type AgentSource,
	type AttachmentRef,
	type Loaded,
	toastFailure,
	useSource,
} from "@/agent/source";
import { ToolCall } from "@/agent/tool";
import { GhostMark } from "@/logo";
import { Markdown } from "@/markdown";
import { SendButton } from "@/send";
import { Skeleton } from "@/skeleton";
import { Unavailable } from "@/unavailable";

// What a new chat offers to ask, to show what the agent can do: in a column, each `prompt` as a
// pill; on a page, each as a card, Linear-style, its icon, `title` and `text` saying what it does.
type Example = {
	icon: LucideIcon;
	title: string;
	text: string;
	prompt: string;
};

const EXAMPLES: Example[] = [
	{
		icon: Inbox,
		title: "Catch up on your leads",
		text: "What they posted, commented and reacted to today",
		prompt: "What did my leads post today?",
	},
	{
		icon: ListTodo,
		title: "Review proposals",
		text: "The suggested engagement waiting for you",
		prompt: "Which proposals are waiting for me?",
	},
	{
		icon: NotebookPen,
		title: "Write notes on a lead",
		text: "How to engage with them, for the next proposals",
		prompt: "Help me write notes about how to engage with a lead.",
	},
];

// One chat: its messages, then the box to write the next one. A new chat (`chatId` null) is only
// created when its first message is sent, so opening the panel leaves no empty chats behind.
// `proposalId` is attached to a new chat's first message: the proposal the user asked to revise.
// The idea or post they asked about is in the draft itself, as a reference (reference.ts).
// `layout` (agent.tsx) holds it edge to edge in a column, or to a centred column on a page.
export function Conversation({
	chatId,
	draft,
	proposalId,
	layout,
	onStarted,
}: {
	chatId: string | null;
	draft: string;
	proposalId: string | null;
	layout: AgentLayout;
	onStarted: (chatId: string) => void;
}) {
	if (chatId === null) {
		return <NewChat draft={draft} proposalId={proposalId} layout={layout} onStarted={onStarted} />;
	}
	return <Existing chatId={chatId} draft={draft} layout={layout} />;
}

// Where what a chat shows sits across the agent's box, which scrolls edge to edge: room round it
// in a column; on a page, the reading width (42rem) in the middle, as the window's other reading
// columns are (a draft, the settings), with more room above and below.
const column = cva("flex flex-col gap-3", {
	variants: {
		layout: { column: "p-4", page: "mx-auto w-full max-w-2xl px-6 py-8" },
	},
});

// A chat not started yet: what the agent can do, or the proposal to revise, and the box to write
// the first message in. In a column, they sit at the foot, the box under them; on a page, in the
// middle of it, Linear-style (`PageStart`).
function NewChat({
	draft,
	proposalId,
	layout,
	onStarted,
}: {
	draft: string;
	proposalId: string | null;
	layout: AgentLayout;
	onStarted: (chatId: string) => void;
}) {
	const subject: Subject = {
		proposalId,
		referenced: partsOf(draft).some(isReference),
	};
	const source = useSource();
	// The first message while it is on its way, shown at once as sent (`Pending`) where the
	// opening was, the send button held meanwhile. `starting` is read at once, so a second Enter
	// in the same moment (before `pending` renders) is turned away too.
	const [pending, setPending] = useState<Outgoing | null>(null);
	const starting = useRef(false);

	// The chat is made with its first message, one at a time (`startWith`); refused, neither is
	// kept, and the box gets back what was written. A second send while one is on its way is
	// ignored, so a slow first message never starts two chats.
	async function send(text: string, images: MessageImage[], files: FileToSend[]) {
		if (starting.current) return false;
		starting.current = true;
		setPending({ text, after: 0 });
		const started = startWith(source, { text, proposalId, ...carriedBy(text), images, files });
		const sent = await toastFailure(source, started);
		starting.current = false;
		setPending(null);
		// Started, the promise holds the new chat's id; refused, it is never read again.
		if (sent) onStarted(await started);
		return sent;
	}

	const pick = (text: string) => send(text, [], []);
	const sending = pending !== null;
	if (layout === "page") {
		return (
			<PageStart subject={subject} pending={pending} onPick={pick}>
				<Composer draft={draft} answering={sending} layout={layout} fresh onSend={send} />
			</PageStart>
		);
	}
	return (
		<>
			<div className="flex flex-1 flex-col justify-end gap-2 overflow-y-auto p-4">
				<Opening subject={subject} pending={pending} onPick={pick} />
			</div>
			<Composer draft={draft} answering={sending} layout={layout} fresh onSend={send} />
		</>
	);
}

// Over a new chat's box in a column: the first message on its way (`Pending`), else what the
// chat may be about and what to ask (`ColumnOpening`).
function Opening({
	subject,
	pending,
	onPick,
}: {
	subject: Subject;
	pending: Outgoing | null;
	onPick: (text: string) => void;
}) {
	if (pending !== null) return <Pending pending={pending} count={0} />;
	return <ColumnOpening subject={subject} onPick={onPick} />;
}

// What a message carries for the app to read, from the references in its text: the ideas and
// posts, kept with it as they stand then, and the mentions, whose source sends what they refer
// to (the page beside the extension's panel).
//
//   "@[A](idea:i1) and @[Jane Doe](page:page)" → attachments [idea i1], mentions ["page"]
export function carriedBy(text: string): {
	attachments: AttachmentRef[];
	mentions: string[];
} {
	return { attachments: attachmentsOf(text), mentions: mentionsOf(text) };
}

function isReference(part: Part): boolean {
	return part.type === "reference";
}

// Starts a chat with its first message, and answers with its id. A chat exists only with its
// first message: should the message be refused (the network, an image the app won't take), the
// chat just made is deleted again, and the refusal goes on to the caller. Its deletion failing
// too only leaves the chat, as before; the refusal is still what is reported.
//
//   startChat → c1; sendMessage(c1) ok      → "c1"
//   startChat → c1; sendMessage(c1) refused → deleteChat(c1), throws why it was refused
export async function startWith(
	source: AgentSource,
	message: {
		text: string;
		proposalId: string | null;
		attachments: AttachmentRef[];
		mentions: string[];
		images: MessageImage[];
		files: FileToSend[];
	},
): Promise<string> {
	const chat = await source.startChat();
	const sent = await safe(() => source.sendMessage({ chatId: chat.id, ...message }));
	if (!sent.errored()) return chat.id;
	await safe(() => source.deleteChat(chat.id));
	throw sent.error();
}

// What the agent can do, said once: under the page's heading, or alone in a column.
const ABOUT =
	"Ask anything about your leads, their activity and the suggested engagement, or ask for something to be done.";

// What a new chat is about, given when it was opened from something: the proposal to revise, or
// whether its draft references something (an idea or a post asked about, in its text); neither
// for a chat opened on its own.
type Subject = { proposalId: string | null; referenced: boolean };

// What a new chat is about, above its box: a proposal's card; an idea or a post sits in the
// draft's text, as its chip, so nothing here.
function SubjectCard({ subject }: { subject: Subject }) {
	if (subject.proposalId !== null) return <Carried proposalId={subject.proposalId} />;
	return null;
}

// Whether a new chat is about something: then it shows that, rather than what the agent can do.
function hasSubject(subject: Subject): boolean {
	return subject.proposalId !== null || subject.referenced;
}

// A new chat in a column: about a proposal, its card; about an idea or a post, nothing over its
// box, whose text holds it; any other, what the agent can do, with a few questions as pills.
function ColumnOpening({ subject, onPick }: { subject: Subject; onPick: (text: string) => void }) {
	if (hasSubject(subject)) return <SubjectCard subject={subject} />;
	return (
		<>
			<p className="text-body-md text-ink">{ABOUT}</p>
			<Suggestions onPick={onPick} />
		</>
	);
}

function Suggestions({ onPick }: { onPick: (text: string) => void }) {
	return (
		<ul className="flex flex-col gap-2">
			{EXAMPLES.map((example) => (
				<li key={example.prompt}>
					<button
						type="button"
						className="cursor-pointer rounded-full border border-hairline px-4 py-2 text-start text-body-sm text-body hover:bg-hairline-soft hover:text-ink"
						onClick={() => onPick(example.prompt)}
					>
						{example.prompt}
					</button>
				</li>
			))}
		</ul>
	);
}

// A new chat on a page, Linear-style: in the middle of the page, at the reading width, the mark as
// a ghost (or the proposal to revise), the box to write in (`children`) over the ghost's foot,
// and examples to start from as cards under it, three side by side where the page is wide enough
// (36rem), else one over another. The box sits on the panel's own fill, so the ghost's lines stop
// at its edge rather than show through its lighter wash.
//
//               ╲╲    ╱╱
//                ╲╲  ╱╱
//          ┌──────────────────────────────────┐
//          │ Ask Xsocial…                   ↑ │
//          └──────────────────────────────────┘
//          Get started with an example
//          ┌──────────┐ ┌──────────┐ ┌──────────┐
//          │ ▢        │ │ ☑        │ │ ✎        │
//          │ Catch up │ │ Review   │ │ Write    │
//          └──────────┘ └──────────┘ └──────────┘
function PageStart({
	subject,
	pending,
	onPick,
	children,
}: {
	subject: Subject;
	pending: Outgoing | null;
	onPick: (text: string) => void;
	children: ReactNode;
}) {
	return (
		<div className="flex flex-1 flex-col overflow-y-auto">
			<div className="m-auto flex w-full max-w-2xl flex-col gap-6 px-6 py-10">
				<h1 className="sr-only">Ask the Xsocial agent</h1>
				<Over subject={subject} pending={pending} />
				<div className="relative rounded-md bg-canvas-elevated">{children}</div>
				<Examples subject={subject} onPick={onPick} />
			</div>
		</div>
	);
}

// Over the box: the first message on its way (`Pending`); a proposal to revise, as its card; or
// the mark as a ghost (an idea or a post sits in the box itself), 320px wide (276px tall, by its
// 348 × 300 box), at most the column's width, pulled 104px down under the box, which so covers
// its last 104 − 24 (the column's gap) = 80px.
function Over({ subject, pending }: { subject: Subject; pending: Outgoing | null }) {
	if (pending !== null) return <Pending pending={pending} count={0} />;
	if (subject.proposalId !== null) return <SubjectCard subject={subject} />;
	return <GhostMark className="mx-auto -mb-26 h-auto w-66 max-w-full" />;
}

// The examples under the box, as cards; none on a chat about something, which has its own
// subject.
function Examples({ subject, onPick }: { subject: Subject; onPick: (text: string) => void }) {
	if (hasSubject(subject)) return null;
	return (
		<section aria-labelledby="agent-examples" className="flex flex-col gap-3">
			<h2 id="agent-examples" className="px-1 text-body-sm text-mute">
				Get started with an example
			</h2>
			<ul className="grid grid-cols-1 gap-2 @xl:grid-cols-3">
				{EXAMPLES.map((example) => (
					<ExampleCard key={example.prompt} example={example} onPick={onPick} />
				))}
			</ul>
		</section>
	);
}

// One example: its icon, then what it does, asked when pressed.
function ExampleCard({ example, onPick }: { example: Example; onPick: (text: string) => void }) {
	const Icon = example.icon;
	return (
		<li className="flex">
			<button
				type="button"
				title={example.prompt}
				className="flex w-full cursor-pointer flex-col items-start gap-6 rounded-md border border-hairline p-4 text-start transition-colors hover:bg-hairline-soft"
				onClick={() => onPick(example.prompt)}
			>
				<Icon aria-hidden="true" className="size-4 text-mute" />
				<span className="flex flex-col gap-1">
					<span className="text-label-sm text-ink">{example.title}</span>
					<span className="text-body-sm text-mute">{example.text}</span>
				</span>
			</button>
		</li>
	);
}

// A chat already started, as the agent reads it (opened.ts, `useOpenChat`): whole as it opens,
// then only what changed as Claude's answer arrives and each tool it calls starts and ends.
function Existing({
	chatId,
	draft,
	layout,
}: {
	chatId: string;
	draft: string;
	layout: AgentLayout;
}) {
	const source = useSource();
	const view = useOpenedChat();
	// The message on its way, shown at once as sent (`Pending`) until the chat is read back with
	// it: its text, and how many messages the chat had when it went. Refused, it goes.
	const [pending, setPending] = useState<Outgoing | null>(null);

	async function send(text: string, images: MessageImage[], files: FileToSend[]) {
		setPending({ text, after: countOf(view) });
		const sent = await toastFailure(
			source,
			source.sendMessage({ chatId, text, proposalId: null, ...carriedBy(text), images, files }),
		);
		if (!sent) setPending(null);
		return sent;
	}

	if (view.state === "loading") return <ChatSkeleton layout={layout} />;
	if (view.state === "failed") return <Unavailable what="the chat" />;
	if (view.data === null)
		return <p className="p-4 text-body-md text-mute">This chat was deleted.</p>;
	return (
		<>
			<Messages view={view.data} layout={layout} pending={pending} />
			<Dock layout={layout}>
				<Composer
					draft={draft}
					answering={view.data.answering}
					layout={layout}
					fresh={false}
					onSend={send}
				/>
			</Dock>
		</>
	);
}

// A message on its way: its text, as the box held it, and how many messages its chat had when it
// went, so it shows until the chat holds more.
type Outgoing = { text: string; after: number };

// How many messages a chat read so far holds; 0 while it loads or after it was deleted.
function countOf(view: Loaded<ChatView | null>): number {
	if (view.state !== "ready" || view.data === null) return 0;
	return view.data.messages.length;
}

// The messages, oldest first, then the one on its way (`pending`), kept scrolled to the latest
// as new ones arrive. The box scrolls edge to edge, its scrollbar at the agent's edge; the
// messages sit in it by `layout`.
//
// Scrolled by setting its own position, never by `scrollIntoView`, which scrolls every box
// around it too: docked in the window, the window itself scrolled to follow each answer.
function Messages({
	view,
	layout,
	pending,
}: {
	view: ChatView;
	layout: AgentLayout;
	pending: Outgoing | null;
}) {
	const scroller = useRef<HTMLDivElement>(null);
	const count = view.messages.length;
	const going = pending !== null && count <= pending.after;
	// biome-ignore lint/correctness/useExhaustiveDependencies: scrolls when a message, the one on its way or the typing line is added.
	useEffect(() => {
		const box = scroller.current;
		if (box !== null) box.scrollTop = box.scrollHeight;
	}, [count, view.answering, going]);

	return (
		<div ref={scroller} className="flex flex-1 flex-col overflow-y-auto">
			<div className={column({ layout })}>
				{view.messages.map((message) => (
					<Bubble key={message.id} message={message} />
				))}
				<Pending pending={pending} count={count} />
				<Typing answering={view.answering} />
			</div>
		</div>
	);
}

// The message just sent, before the chat is read back with it: where it will stand, as it was
// written, fainter, "Sending…" under it. Gone once the chat holds more messages than it did.
//
//                  ┌──────────────────────────────────────────────┐
//                  │ [📄 script.txt] here is more context          │   (60% opacity)
//                  └──────────────────────────────────────────────┘
//                                                         Sending…
function Pending({ pending, count }: { pending: Outgoing | null; count: number }) {
	if (pending === null || count > pending.after) return null;
	return (
		<div className="flex flex-col items-end gap-1" aria-live="polite">
			<p
				dir="auto"
				className="max-w-[85%] whitespace-pre-wrap rounded-md bg-hairline-soft px-3 py-2 text-body-md text-ink opacity-60"
			>
				{partsOf(pending.text).map((part, at) => (
					<PendingPart key={keyOf(part, at)} part={part} />
				))}
			</p>
			<span className="text-body-sm text-mute">Sending…</span>
		</div>
	);
}

function PendingPart({ part }: { part: Part }) {
	if (part.type === "text") return part.text;
	return <ReferenceChip reference={part.reference} />;
}

// One message, by who it is from: the user's on a soft grey block at the end of the line, under
// the card of the proposal it carries, the chip of the page it carried and the images sent with
// it; a tool the agent called as a line with its status, which opens to what it was given, and the
// card of the proposal it read or rewrote; the agent's answer as formatted Markdown; why it could
// not answer in the error red; the chat compacted as a divider opening to its summary
// (compaction.tsx). Text in any language lays itself out.
function Bubble({ message }: { message: Message }) {
	if (message.role === "user") {
		return (
			<div
				className="flex flex-col gap-2"
				{...quoteSource({ title: "your message in this chat", kind: "chat", id: message.chatId })}
			>
				<Carried proposalId={message.proposalId} />
				<SentPage message={message} />
				<SentImages images={message.images} />
				<Written message={message} />
			</div>
		);
	}
	if (message.role === "tool") {
		return (
			<div className="flex flex-col gap-2">
				<ToolCall message={message} />
				<Carried proposalId={message.toolStatus === "done" ? message.proposalId : null} />
				<Made message={message} />
			</div>
		);
	}
	if (message.role === "error") {
		return <p className="text-body-sm text-error">{message.text}</p>;
	}
	if (message.role === "compaction") return <Compaction message={message} />;
	return (
		<div
			{...quoteSource({
				title: "the agent's answer in this chat",
				kind: "chat",
				id: message.chatId,
			})}
		>
			<Answer text={message.text} />
		</div>
	);
}

// What the user wrote, on a soft grey block at the end of the line, each reference in it as the
// chip it was in the box, where it was put; a file's chip opens the file.
//
//                  ┌──────────────────────────────────────────────┐
//                  │ [💡 Why we hire slowly] draft a post from it. │
//                  └──────────────────────────────────────────────┘
//
// What it quoted (text selected in the app, quote.ts) shows as a quote above what was written,
// a hairline at its start, where it is from under it, a chip when it is of an item.
function Written({ message }: { message: Message }) {
	return (
		<div
			dir="auto"
			className="flex max-w-[85%] flex-col gap-1.5 self-end whitespace-pre-wrap rounded-md bg-hairline-soft px-3 py-2 text-body-md text-ink"
		>
			{blocksOf(message.text).map((block, at) => (
				<WrittenBlock key={blockKeyOf(block, at)} block={block} message={message} />
			))}
		</div>
	);
}

// A part of what the user wrote: a quote, or their own words.
function WrittenBlock({ block, message }: { block: Block; message: Message }) {
	const parts = partsOf(block.text).map((part, at) => (
		<WrittenPart key={keyOf(part, at)} part={part} message={message} />
	));
	if (block.kind === "quote") {
		return <blockquote className="border-hairline border-s-2 ps-2 text-body">{parts}</blockquote>;
	}
	return <p>{parts}</p>;
}

function WrittenPart({ part, message }: { part: Part; message: Message }) {
	if (part.type === "text") return part.text;
	const file = sentFileOf(part.reference, message.files);
	if (file === null) return <ReferenceChip reference={part.reference} />;
	return <FileChip reference={part.reference} file={{ chatId: message.chatId, fileId: file.id }} />;
}

// A sent file's chip, pressed to open the file in the system's own app for it (the source's
// `openFile`); why it couldn't, reported.
function FileChip({
	reference,
	file,
}: {
	reference: Reference;
	file: { chatId: string; fileId: string };
}) {
	const source = useSource();
	return (
		<button
			type="button"
			title={`Open ${reference.title}`}
			onClick={() => toastFailure(source, source.openFile(file))}
			className="cursor-pointer rounded-sm align-bottom transition-opacity hover:opacity-80 focus-visible:outline-2 focus-visible:outline-link"
		>
			<ReferenceChip reference={reference} />
		</button>
	);
}

// A part's key: where it is in the text, which never reorders once sent.
function keyOf(part: Part, at: number): string {
	return `${part.type}-${at}`;
}

// A block's key, the same way: a quote or the user's words, where it is in the message.
function blockKeyOf(block: Block, at: number): string {
	return `${block.kind}-${at}`;
}

// The page a message carried, as a chip over it, at the end of the line: only for one sent before
// references were inline, whose text doesn't name the page itself.
function SentPage({ message }: { message: Message }) {
	if (message.page === null) return null;
	if (mentionsOf(message.text).includes("page")) return null;
	return (
		<div className="flex max-w-[85%] self-end">
			<Chip label={message.page.title} />
		</div>
	);
}

// The images a message was sent with, small, at the end of the line, in the order sent.
//
//                                              [▣] [▣]
//                                   Save this as a ref, it's Stripe's
function SentImages({ images }: { images: Message["images"] }) {
	if (images.length === 0) return null;
	return (
		<ul
			aria-label="Images sent"
			className="flex max-w-[85%] flex-wrap justify-end gap-1.5 self-end"
		>
			{images.map((image) => (
				<SentImage key={image.id} id={image.id} />
			))}
		</ul>
	);
}

// One image sent with a message, read from the app once (`shownImage`) and kept for the chat; its
// shape while it loads, and nothing should it be gone.
function SentImage({ id }: { id: string }) {
	const source = useSource();
	const [shown, setShown] = useState<string | null>(null);
	const [gone, setGone] = useState(false);

	useEffect(() => {
		let current = true;
		shownImage(id, source).then(
			(url) => current && setShown(url),
			() => current && setGone(true),
		);
		return () => {
			current = false;
		};
	}, [id, source]);

	if (gone) return null;
	if (shown === null) {
		return (
			<li>
				<Skeleton className="size-20 rounded-md" label="Loading an image" />
			</li>
		);
	}
	return (
		<li>
			<img
				src={shown}
				alt="Sent with the message"
				className="size-20 rounded-md border border-hairline object-cover"
			/>
		</li>
	);
}

// The images read so far, by id, as `data:` addresses: an image sent never changes, so it is read
// once while the panel is open, not on every refresh of the chat (the extension's, every 1.5 s).
const SHOWN = new Map<string, Promise<string>>();

// The image `id` as a `data:` address, read from the app the first time; one that failed is
// read again the next time it is asked for.
function shownImage(id: string, source: AgentSource): Promise<string> {
	const known = SHOWN.get(id);
	if (known !== undefined) return known;
	const reading = source
		.messageImage(id)
		.then((image) => `data:${image.mediaType};base64,${image.data}`);
	SHOWN.set(id, reading);
	reading.catch(() => SHOWN.delete(id));
	return reading;
}

// The agent's answer, its links opened by the app.
function Answer({ text }: { text: string }) {
	const source = useSource();
	return <Markdown text={text} openLink={(url) => toastFailure(source, source.openLink(url))} />;
}

// What a tool call made or read, each as its card (card.tsx), in order: the post the agent
// drafted, the idea it added; nothing for a call that failed, or one about nothing of the kind.
function Made({ message }: { message: Message }) {
	if (message.toolStatus !== "done" || message.attachments.length === 0) return null;
	return (
		<ul className="flex flex-col gap-2">
			{message.attachments.map((attachment) => (
				<li key={`${attachment.kind}:${attachment.id}`}>
					<AttachmentCard attachment={attachment} />
				</li>
			))}
		</ul>
	);
}

// A proposal's card, as the app draws it (the source's `Proposal`).
function Carried({ proposalId }: { proposalId: string | null }) {
	const { Proposal } = useSource();
	if (proposalId === null) return null;
	return <Proposal proposalId={proposalId} />;
}

// Claude's answer on its way: a few lines in its shape. Answers that use tools can take a minute.
function Typing({ answering }: { answering: boolean }) {
	if (!answering) return null;
	return (
		<div className="flex flex-col gap-2">
			<Skeleton className="h-4 w-3/4" label="Xsocial is answering" />
			<Skeleton className="h-4 w-1/2" />
		</div>
	);
}

// The box to write in (box.tsx): Enter sends, Shift+Enter starts a new line. Held while Claude
// answers, as a chat takes one message at a time. Starts with the draft the panel was opened
// with, if any, and what it references inline as chips: "Ask the agent" on an idea opens it on
// "[💡 Why we hire slowly] Let's draft a post from this idea."
//
// "@" opens a menu over the box of what can be referenced (choices.ts): the org's ideas and
// posts, searched as one types, and the app's mentions (the page beside the extension's panel);
// the one picked goes in the text as a chip ("Why we hire slowly", "Jane Doe | LinkedIn"), and
// the message sends what it refers to (`carriedBy`).
//
// Files go with a message too (an image, a PDF, a deck, a spreadsheet, a text, up to 10 of them,
// each up to 10 MB): pasted in the box, dropped on it, or picked with the attach button beside
// Send. Each goes in the text as a chip named after it, where the caret is (files.ts), and goes
// with the message while its chip is there: Backspace takes it off. An image goes as a file too,
// which the agent opens as it opens a PDF (desktop/src-tauri/src/uploads.rs). Send waits until
// every file is read, and they clear once it is sent.
//
// In a column it spans the agent's width; on a page, the reading column the messages sit in.
function Composer({
	draft,
	answering,
	layout,
	fresh,
	onSend,
}: {
	draft: string;
	answering: boolean;
	layout: AgentLayout;
	// Whether it writes a new chat's first message, which its hint asks for ("Ask Xsocial…").
	fresh: boolean;
	onSend: (text: string, images: MessageImage[], files: FileToSend[]) => Promise<boolean>;
}) {
	const source = useSource();
	const offered = source.useMentions();
	// What is written, each reference as its marker (reference.ts).
	const [text, setText] = useState(draft);
	// The files whose chips were put in the text, each ready once read.
	const [held, setHeld] = useState<Held[]>([]);
	// Whether files are dragged over the box, which then says it takes them.
	const [over, setOver] = useState(false);
	// Whether a message is on its way: the send button spins and holds meanwhile. `inFlight` is
	// read at once, so a second Enter in the same moment (before `sending` renders) is turned
	// away too: one message goes, however many times Enter is pressed.
	const [sending, setSending] = useState(false);
	const inFlight = useRef(false);
	const empty = text.trim() === "";
	const preparing = held.some((file) => file.sent === null);
	const editor = useMessageBox({
		draft,
		placeholder: placeholder(fresh),
		find: (query) =>
			choicesFor({ offered, query, search: source.searchReferences, report: source.report }),
		onChange: setText,
		onSubmit: send,
		onFiles: attach,
	});

	// Sends the text and the files whose chips are in it. No images apart: an image is a file.
	// The box empties at once, Linear-style, the message showing as on its way where it is sent
	// (`onSend`'s, `Pending`), and the box free to write the next; refused, what was written comes
	// back, chips and all. Files put in while it goes stay for the next message.
	async function send() {
		// Nothing written, the agent still answering, a file not ready, or one on its way: not yet.
		if (empty || answering || preparing || inFlight.current) return;
		inFlight.current = true;
		setSending(true);
		const written = text;
		const going = held.map((file) => file.id);
		const outgoing = sendingFiles(text, readFiles(held));
		clearText(editor);
		setText("");
		const sent = await onSend(outgoing.text, [], outgoing.files);
		inFlight.current = false;
		setSending(false);
		if (sent) {
			setHeld((now) => now.filter((file) => !going.includes(file.id)));
			return;
		}
		setText(restoreText(editor, written));
	}

	// Puts each file in the text as a chip where the caret is, as many as fit under 10, each
	// under 10 MB, read to send meanwhile; one that can't be read is taken off, saying why.
	function attach(files: File[]) {
		const { taken, refused } = filesTaken(files, held.length);
		for (const why of refused) source.report(why);
		const added = taken.map((file) => ({ id: crypto.randomUUID(), name: file.name, file }));
		setHeld((now) => [...now, ...added.map(({ id, name }) => ({ id, name, sent: null }))]);
		insertReferences(
			editor,
			added.map(({ id, name }) => fileReference(id, name)),
		);
		for (const { id, file } of added) {
			readFile(file).then(
				(read) =>
					setHeld((now) => now.map((each) => (each.id === id ? { ...each, sent: read } : each))),
				(error: Error) => {
					source.report(`${file.name} could not be read: ${error.message}`);
					setHeld((now) => now.filter((each) => each.id !== id));
				},
			);
		}
	}

	// One soft box with a hairline edge, the same focused or not (a darker edge while files are
	// dragged over it), the text borderless and outline-free inside it, the attach button and the
	// send button along its bottom. The text grows with its lines up to 12rem (about eight
	// lines), then scrolls. A drop of files here is the box's alone: what is around it (Refs,
	// which takes dropped files too) never hears of it.
	return (
		<form
			className={box({ over, layout })}
			onMouseDown={focusText}
			onSubmit={(event) => {
				event.preventDefault();
				send();
			}}
			onDragOver={(event) => {
				if (!event.dataTransfer.types.includes("Files")) return;
				event.preventDefault();
				event.stopPropagation();
				event.dataTransfer.dropEffect = "copy";
				setOver(true);
			}}
			onDragLeave={(event) => {
				// Moving onto the text area or a button inside the box isn't leaving it.
				const into = event.relatedTarget;
				if (into instanceof Node && event.currentTarget.contains(into)) return;
				setOver(false);
			}}
			onDrop={(event) => {
				if (!event.dataTransfer.types.includes("Files")) return;
				event.preventDefault();
				event.stopPropagation();
				setOver(false);
				attach(Array.from(event.dataTransfer.files));
			}}
		>
			<MessageText editor={editor} />
			<div className="flex items-center justify-between">
				<AttachButton onPick={attach} />
				<SendButton
					label="Send"
					hint="Send (Enter)"
					disabled={empty || answering || preparing}
					busy={sending}
				/>
			</div>
		</form>
	);
}

// The box, Linear-style: lifted barely a step off the panel, the soft grey at half strength over
// it (dark: #1f1f1f at 50% over #111111 → about #181818; light: #f2f2f2 over white → #f9f9f9),
// its corners 12px; its hairline edge, darker while files are dragged over it, to say it takes
// them. 12px round it in a column; on a page none, what holds it placing it (`PageStart` on a new
// chat, `Dock` on a chat started).
const box = cva(
	"relative flex cursor-text flex-col gap-2 rounded-md border bg-hairline-soft/50 p-3",
	{
		variants: {
			over: { true: "border-mute", false: "border-hairline" },
			layout: { column: "m-3", page: "" },
		},
	},
);

// A press anywhere in the box but its buttons writes in it, as if the box were the text: the
// empty space under the text and around the buttons included, the caret going back where it was.
// Pressing in the text itself is left to the editor, to place the caret.
function focusText(event: React.MouseEvent<HTMLFormElement>) {
	if (!(event.target instanceof Element)) return;
	if (event.target.closest(".message-box, button")) return;
	event.preventDefault();
	event.currentTarget.querySelector<HTMLElement>(".message-box")?.focus();
}

// Where the box sits under a chat's messages: as it is in a column; on a page, in the middle, as
// wide as the messages' reading column (42rem, less its 24px each side: 624px of box), 24px over
// the page's foot.
function Dock({ layout, children }: { layout: AgentLayout; children: ReactNode }) {
	if (layout === "column") return children;
	return <div className="mx-auto w-full max-w-2xl px-6 pb-6">{children}</div>;
}

// The attach button beside Send, Linear's: a bare 14px paperclip in a 24px circle washed on hover;
// opens the system's picker for any files, several at once, each going in the text as a chip
// (`Composer`).
function AttachButton({ onPick }: { onPick: (files: File[]) => void }) {
	const picker = useRef<HTMLInputElement>(null);
	return (
		<>
			<input
				ref={picker}
				type="file"
				multiple
				hidden
				onChange={(event) => {
					const files = event.currentTarget.files;
					if (files !== null) onPick(Array.from(files));
					event.currentTarget.value = "";
				}}
			/>
			<button
				type="button"
				aria-label="Attach files"
				title="Attach files or images (or paste or drop them)"
				onClick={() => picker.current?.click()}
				className="flex size-6 cursor-pointer items-center justify-center rounded-full text-mute hover:bg-hairline hover:text-ink"
			>
				<Paperclip aria-hidden="true" className="size-3.5" />
			</button>
		</>
	);
}

// The files the box holds that are read, ready to send.
function readFiles(held: Held[]): { id: string; sent: FileToSend }[] {
	return held.flatMap((file) => (file.sent === null ? [] : [{ id: file.id, sent: file.sent }]));
}

// The box's hint: asking the agent on a new chat, replying in one started; that "@" references
// an idea, a post or the page beside the panel; and, once there is a chat to compact, that "/"
// opens the commands.
//
//   new chat → "Ask Xsocial… type @ to reference"
//   started  → "Reply… @ to reference, / for commands"
function placeholder(fresh: boolean): string {
	if (fresh) return "Ask Xsocial… type @ to reference";
	return "Reply… @ to reference, / for commands";
}

// A page a message carried, as a small accent-blue pill: its title on one line, cut short with an
// ellipsis.
function Chip({ label }: { label: string }) {
	return (
		<span className="flex min-w-0 items-center rounded-full bg-link-soft px-2.5 py-0.5 text-body-sm text-link-deep">
			<span className="min-w-0 truncate" title={label}>
				{label}
			</span>
		</span>
	);
}

// A chat on its way: the user's message and an answer, in their shape, where `layout` puts them.
function ChatSkeleton({ layout }: { layout: AgentLayout }) {
	return (
		<div className="flex flex-1 flex-col">
			<div className={column({ layout })}>
				<Skeleton className="h-10 w-2/3 self-end" label="Loading the chat" />
				<Skeleton className="h-16 w-full" />
			</div>
		</div>
	);
}
