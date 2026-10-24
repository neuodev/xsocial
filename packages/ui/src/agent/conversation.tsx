import type { ChatView, Message, MessageImage } from "@xsocial/common";
import { cva, cx } from "class-variance-authority";
import { ArrowUp, ImagePlus, X } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";

import { isImage, MAX_IMAGES, type Picked, shrink } from "@/agent/images";
import { cut, type Typed, typing } from "@/agent/mentions";
import { type AgentSource, attempt, type Mention, useLoad, useSource } from "@/agent/source";
import { ToolCall } from "@/agent/tool";
import { Unavailable } from "@/agent/unavailable";
import { Markdown } from "@/markdown";
import { Skeleton } from "@/skeleton";

// What a new chat offers to ask, to show what the agent can do.
const SUGGESTIONS = [
	"What did my leads post today?",
	"Which proposals are waiting for me?",
	"Help me write notes about how to engage with a lead.",
];

// One chat: its messages, then the box to write the next one. A new chat (`chatId` null) is only
// created when its first message is sent, so opening the panel leaves no empty chats behind.
// `proposalId` is attached to a new chat's first message: the proposal the user asked to revise.
export function Conversation({
	chatId,
	draft,
	proposalId,
	onStarted,
}: {
	chatId: string | null;
	draft: string;
	proposalId: string | null;
	onStarted: (chatId: string) => void;
}) {
	if (chatId === null) {
		return <NewChat draft={draft} proposalId={proposalId} onStarted={onStarted} />;
	}
	return <Existing chatId={chatId} draft={draft} />;
}

function NewChat({
	draft,
	proposalId,
	onStarted,
}: {
	draft: string;
	proposalId: string | null;
	onStarted: (chatId: string) => void;
}) {
	const source = useSource();

	// The chat is made with its first message, which then goes in it; refused, neither is kept
	// open, and the box keeps what was written.
	async function send(text: string, mentions: string[], images: MessageImage[]) {
		return attempt(source, async () => {
			const chat = await source.startChat();
			await source.sendMessage({ chatId: chat.id, text, proposalId, mentions, images });
			onStarted(chat.id);
		});
	}

	return (
		<>
			<div className="flex flex-1 flex-col justify-end gap-2 overflow-y-auto p-4">
				<Opening proposalId={proposalId} onPick={(text) => send(text, [], [])} />
			</div>
			<Composer draft={draft} answering={false} onSend={send} />
		</>
	);
}

// A new chat about a proposal opens on its card, to revise together; any other on what the agent
// can do, with a few questions to start from.
function Opening({
	proposalId,
	onPick,
}: {
	proposalId: string | null;
	onPick: (text: string) => void;
}) {
	if (proposalId !== null) return <Carried proposalId={proposalId} />;
	return (
		<>
			<p className="text-body-md text-ink">
				Ask anything about your leads, their activity and the suggested engagement, or ask for
				something to be done.
			</p>
			<Suggestions onPick={onPick} />
		</>
	);
}

function Suggestions({ onPick }: { onPick: (text: string) => void }) {
	return (
		<ul className="flex flex-col gap-2">
			{SUGGESTIONS.map((text) => (
				<li key={text}>
					<button
						type="button"
						className="cursor-pointer rounded-full border border-hairline px-4 py-2 text-start text-body-sm text-body hover:bg-hairline-soft hover:text-ink"
						onClick={() => onPick(text)}
					>
						{text}
					</button>
				</li>
			))}
		</ul>
	);
}

// A chat already started, read again whenever the source says something changed (Claude's answer
// arriving, or a tool it used changing something).
function Existing({ chatId, draft }: { chatId: string; draft: string }) {
	const source = useSource();
	const view = useLoad(() => source.chat(chatId), chatId);

	async function send(text: string, mentions: string[], images: MessageImage[]) {
		return attempt(source, () =>
			source.sendMessage({ chatId, text, proposalId: null, mentions, images }),
		);
	}

	if (view.state === "loading") return <ChatSkeleton />;
	if (view.state === "failed") return <Unavailable what="the chat" />;
	if (view.data === null)
		return <p className="p-4 text-body-md text-mute">This chat was deleted.</p>;
	return (
		<>
			<Messages view={view.data} />
			<Composer draft={draft} answering={view.data.answering} onSend={send} />
		</>
	);
}

// The messages, oldest first, kept scrolled to the latest as new ones arrive.
function Messages({ view }: { view: ChatView }) {
	const end = useRef<HTMLDivElement>(null);
	const count = view.messages.length;
	// biome-ignore lint/correctness/useExhaustiveDependencies: scrolls when a message or the typing line is added.
	useEffect(() => {
		end.current?.scrollIntoView({ block: "end" });
	}, [count, view.answering]);

	return (
		<div className="flex flex-1 flex-col gap-3 overflow-y-auto p-4">
			{view.messages.map((message) => (
				<Bubble key={message.id} message={message} />
			))}
			<Typing answering={view.answering} />
			<div ref={end} />
		</div>
	);
}

// One message, by who it is from: the user's on a soft grey block at the end of the line, under
// the card of the proposal it carries, the chip of the page it carried and the images sent with
// it; a tool the agent called as a line with its status, which opens to what it was given, and the
// card of the proposal it read or rewrote; the agent's answer as formatted Markdown; why it could
// not answer in the error red. Text in any language lays itself out.
function Bubble({ message }: { message: Message }) {
	if (message.role === "user") {
		return (
			<div className="flex flex-col gap-2">
				<Carried proposalId={message.proposalId} />
				<SentPage page={message.page} />
				<SentImages images={message.images} />
				<p
					dir="auto"
					className="max-w-[85%] self-end whitespace-pre-wrap rounded-md bg-hairline-soft px-3 py-2 text-body-md text-ink"
				>
					{message.text}
				</p>
			</div>
		);
	}
	if (message.role === "tool") {
		return (
			<div className="flex flex-col gap-2">
				<ToolCall message={message} />
				<Carried proposalId={message.toolStatus === "done" ? message.proposalId : null} />
			</div>
		);
	}
	if (message.role === "error") {
		return <p className="text-body-sm text-error">{message.text}</p>;
	}
	return <Answer text={message.text} />;
}

// The page a message carried, as the chip it had in the box: its title, at the end of the line.
function SentPage({ page }: { page: Message["page"] }) {
	if (page === null) return null;
	return (
		<div className="flex max-w-[85%] self-end">
			<Chip label={page.title} />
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
	return <Markdown text={text} openLink={(url) => attempt(source, () => source.openLink(url))} />;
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

// The box to write in: Enter sends, Shift+Enter starts a new line. Held while Claude answers, as a
// chat takes one message at a time. Starts with the draft the panel was opened with, if any.
//
// Where the app offers mentions (the source's `useMentions`), "@" opens a menu of them above the
// box, narrowed as the name is typed: Enter or Tab attaches the one highlighted, the arrows move
// between them, Escape closes it. An attached mention leaves the text, which keeps only what the
// user wrote, and shows as a chip above it, naming what it refers to ("Jane Doe | LinkedIn"), with
// a cross to take it off; it goes with the message, and the chips clear once it is sent.
//
// Images go with a message too, up to 10: pasted in the box, dropped on it, or picked with the
// image button beside Send. Each is shrunk to send (images.ts) and shows as a thumbnail above the
// text, with a cross to take it off; Send waits until every one is ready, and they clear once
// the message is sent. What isn't an image is refused, saying so.
function Composer({
	draft,
	answering,
	onSend,
}: {
	draft: string;
	answering: boolean;
	onSend: (text: string, mentions: string[], images: MessageImage[]) => Promise<boolean>;
}) {
	const source = useSource();
	const offered = source.useMentions();
	const [text, setText] = useState(draft);
	const [caret, setCaret] = useState(draft.length);
	// The names of the mentions attached, in the order picked.
	const [attached, setAttached] = useState<string[]>([]);
	// The images attached, in the order added, each ready once shrunk.
	const [images, setImages] = useState<Attaching[]>([]);
	// Whether files are dragged over the box, which then says it takes them.
	const [over, setOver] = useState(false);
	// The "@" whose menu Escape closed, by where it is, so it stays closed until another is typed.
	const [dismissed, setDismissed] = useState<number | null>(null);
	const [highlighted, setHighlighted] = useState(0);
	const input = useRef<HTMLTextAreaElement>(null);
	const empty = text.trim() === "";
	const shrinking = images.some((image) => image.picked === null);
	useGrow(input, text);
	useFocusOnOpen(input);
	const moveCaret = useCaret(input, text);

	const at = typing(text, caret);
	const choices = choicesFor({ offered, attached, at, dismissed });
	const choice = choices.at(Math.min(highlighted, choices.length - 1));

	async function send() {
		// Nothing written, the agent still answering, or an image still being shrunk: not yet.
		if (empty || answering || shrinking) return;
		const ready = images.flatMap((image) => (image.picked === null ? [] : [image.picked]));
		if (!(await onSend(text, attached, ready.map(sent)))) return;
		setText("");
		setAttached([]);
		setImages([]);
	}

	// Adds the images among `files`, as many as fit under 10, each shown as it is shrunk; a file
	// that isn't an image, one past the 10th, or one that can't be read is left out, saying why.
	function attach(files: File[]) {
		const { taken, refused } = takenOf(files, MAX_IMAGES - images.length);
		for (const why of refused) source.report(why);
		const added = taken.map((file) => ({ id: crypto.randomUUID(), file, picked: null }));
		setImages((now) => [...now, ...added]);
		for (const image of added) {
			shrink(image.file).then(
				(picked) =>
					setImages((now) =>
						now.map((each) => (each.id === image.id ? { ...each, picked } : each)),
					),
				(error: Error) => {
					source.report(error.message);
					setImages((now) => now.filter((each) => each.id !== image.id));
				},
			);
		}
	}

	function unattach(id: string) {
		setImages(images.filter((image) => image.id !== id));
		input.current?.focus();
	}

	function write(next: string, nextCaret: number) {
		setText(next);
		setCaret(nextCaret);
		setHighlighted(0);
	}

	function pick(mention: Mention) {
		if (at === null) return;
		const left = cut({ text, at, caret });
		write(left.text, left.caret);
		moveCaret(left.caret);
		setAttached([...attached, mention.name]);
	}

	function detach(name: string) {
		setAttached(attached.filter((other) => other !== name));
		input.current?.focus();
	}

	// The menu's keys while it is open; false for a key it leaves to the text area.
	function steer(event: React.KeyboardEvent): boolean {
		if (choice === undefined || at === null) return false;
		if (event.key === "ArrowDown" || event.key === "ArrowUp") {
			const step = event.key === "ArrowDown" ? 1 : choices.length - 1;
			setHighlighted((highlighted + step) % choices.length);
			return true;
		}
		if (event.key === "Escape") {
			setDismissed(at.start);
			return true;
		}
		if ((event.key === "Enter" && !event.shiftKey) || event.key === "Tab") {
			pick(choice);
			return true;
		}
		return false;
	}

	// A press anywhere in the box but the send button writes in it, as if the box were the text
	// area: the empty space under the text and around the button included. Pressing in the text
	// area itself is left to the browser, to place the caret.
	function focusInput(event: React.MouseEvent) {
		if (!(event.target instanceof Element)) return;
		if (event.target.closest("textarea, button")) return;
		event.preventDefault();
		input.current?.focus();
	}

	// One soft box with a hairline edge, the same focused or not (a darker edge while files are
	// dragged over it), the text area borderless and outline-free inside it, the image button and
	// the send button along its bottom. The text area grows with its lines up to `max-h-48`
	// (12rem, about eight lines), then scrolls. A drop of files here is the box's alone: what is
	// around it (Refs, which takes dropped files too) never hears of it.
	return (
		<form
			className={box({ over })}
			onMouseDown={focusInput}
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
				// Moving onto the text area or a thumbnail inside the box isn't leaving it.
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
			<MentionMenu choices={choices} highlighted={choice} onPick={pick} />
			<Attached offered={offered} attached={attached} onDetach={detach} />
			<Thumbnails images={images} onRemove={unattach} />
			<textarea
				ref={input}
				aria-label="Message the Xsocial agent"
				dir="auto"
				rows={2}
				value={text}
				placeholder={placeholder(offered)}
				onChange={(event) => {
					const area = event.currentTarget;
					write(area.value, area.selectionStart);
				}}
				onSelect={(event) => setCaret(event.currentTarget.selectionStart)}
				onKeyDown={(event) => {
					if (steer(event)) return event.preventDefault();
					if (event.key !== "Enter" || event.shiftKey) return;
					event.preventDefault();
					send();
				}}
				onPaste={(event) => {
					const files = Array.from(event.clipboardData.files);
					if (files.length === 0) return;
					event.preventDefault();
					attach(files);
				}}
				className="max-h-48 min-w-0 resize-none overflow-y-auto bg-transparent text-body-md text-ink outline-none placeholder:text-faint"
			/>
			<div className="flex items-center justify-between">
				<AttachButton full={images.length >= MAX_IMAGES} onPick={attach} />
				<SendButton disabled={empty || answering || shrinking} />
			</div>
		</form>
	);
}

// The box: its hairline edge, darker while files are dragged over it, to say it takes them.
const box = cva(
	"relative m-3 flex cursor-text flex-col gap-2 rounded-lg border bg-hairline-soft p-3",
	{ variants: { over: { true: "border-mute", false: "border-hairline" } } },
);

// An image attached in the box: the file, and what it is sent as once shrunk (null meanwhile).
type Attaching = { id: string; file: File; picked: Picked | null };

// An image as the app takes it, without what only the box shows.
function sent(picked: Picked): MessageImage {
	return { mediaType: picked.mediaType, data: picked.data };
}

// Which of `files` are taken, as many images as `room` leaves, in order, and why each other is
// refused: not an image, or past the 10th.
//
// | files                          | room | taken        | refused                              |
// | ------------------------------ | ---- | ------------ | ------------------------------------ |
// | a.png, b.pdf                   | 10   | a.png        | "b.pdf isn't an image…"              |
// | a.png, c.png, d.png            | 2    | a.png, c.png | "A message carries at most 10 images…" |
export function takenOf(files: File[], room: number): { taken: File[]; refused: string[] } {
	const pictures = files.filter(isImage);
	const others = files.filter((file) => !isImage(file));
	const refused = others.map(
		(file) => `${file.name} isn't an image: only images go with a message.`,
	);
	if (pictures.length > room) {
		refused.push(`A message carries at most ${MAX_IMAGES} images; the rest were left out.`);
	}
	return { taken: pictures.slice(0, Math.max(0, room)), refused };
}

// The images attached, as small thumbnails above the text, each with a cross to take it off; its
// shape while it is shrunk.
function Thumbnails({ images, onRemove }: { images: Attaching[]; onRemove: (id: string) => void }) {
	if (images.length === 0) return null;
	return (
		<ul aria-label="Images to send" className="flex flex-wrap gap-2">
			{images.map((image) => (
				<Thumbnail key={image.id} image={image} onRemove={() => onRemove(image.id)} />
			))}
		</ul>
	);
}

function Thumbnail({ image, onRemove }: { image: Attaching; onRemove: () => void }) {
	return (
		<li className="relative">
			<ThumbnailPicture image={image} />
			<button
				type="button"
				aria-label={`Remove ${image.file.name}`}
				onClick={onRemove}
				className="absolute -end-1.5 -top-1.5 flex size-5 cursor-pointer items-center justify-center rounded-full border border-hairline bg-canvas-elevated text-mute hover:text-ink"
			>
				<X aria-hidden="true" className="size-3" />
			</button>
		</li>
	);
}

function ThumbnailPicture({ image }: { image: Attaching }) {
	if (image.picked === null) {
		return <Skeleton className="size-14 rounded-md" label={`Preparing ${image.file.name}`} />;
	}
	return (
		<img
			src={image.picked.shown}
			alt={image.file.name}
			className="size-14 rounded-md border border-hairline object-cover"
		/>
	);
}

// The image button beside Send: opens the system's picker for images, several at once; held once
// 10 are attached.
function AttachButton({ full, onPick }: { full: boolean; onPick: (files: File[]) => void }) {
	const picker = useRef<HTMLInputElement>(null);
	return (
		<>
			<input
				ref={picker}
				type="file"
				accept="image/*"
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
				aria-label="Attach images"
				title="Attach images (or paste or drop them)"
				disabled={full}
				onClick={() => picker.current?.click()}
				className="flex size-8 cursor-pointer items-center justify-center rounded-full text-mute hover:bg-hairline hover:text-ink disabled:cursor-default disabled:opacity-40"
			>
				<ImagePlus aria-hidden="true" className="size-4" />
			</button>
		</>
	);
}

// The box's hint: that "@" mentions, where the app offers mentions.
//   [] → "Reply…"; [page] → "Reply… type @ to mention"
function placeholder(offered: Mention[]): string {
	if (offered.length === 0) return "Reply…";
	return "Reply… type @ to mention";
}

// The mentions the menu offers for the one being typed: those not attached yet whose name starts
// with what follows the "@" so far; none when no mention is being typed, or Escape closed its menu.
//   "@" → all; "@pa" → page; "@pa" with page attached → none; "@x" → none
function choicesFor({
	offered,
	attached,
	at,
	dismissed,
}: {
	offered: Mention[];
	attached: string[];
	at: Typed | null;
	dismissed: number | null;
}): Mention[] {
	if (at === null || at.start === dismissed) return [];
	return offered.filter(
		(mention) => !attached.includes(mention.name) && mention.name.startsWith(at.query),
	);
}

// Puts the user in the box to write in as it opens, so they can type at once: when the panel
// opens on a chat, when they open another or start a new one (each mounts its own box). The
// caret goes at the end of any draft it opened with, and the panel does not scroll to it.
function useFocusOnOpen(input: React.RefObject<HTMLTextAreaElement | null>) {
	useEffect(() => {
		const area = input.current;
		if (area === null) return;
		area.focus({ preventScroll: true });
		area.setSelectionRange(area.value.length, area.value.length);
	}, [input]);
}

// Puts the caret where it is asked once the text it goes in has rendered: a mention picked from
// the menu leaves it where the "@" was, rather than at the end of the text.
function useCaret(input: React.RefObject<HTMLTextAreaElement | null>, text: string) {
	const pending = useRef<number | null>(null);
	// biome-ignore lint/correctness/useExhaustiveDependencies: places the caret once the new text is in.
	useLayoutEffect(() => {
		const area = input.current;
		if (area === null || pending.current === null) return;
		area.setSelectionRange(pending.current, pending.current);
		area.focus();
		pending.current = null;
	}, [input, text]);
	return (caret: number) => {
		pending.current = caret;
	};
}

// The menu of mentions over the box while one is being typed: each its "@name" and what it refers
// to now, the one Enter picks marked. Pressing keeps the focus in the text area.
function MentionMenu({
	choices,
	highlighted,
	onPick,
}: {
	choices: Mention[];
	highlighted: Mention | undefined;
	onPick: (mention: Mention) => void;
}) {
	if (choices.length === 0) return null;
	return (
		<ul
			aria-label="Mentions"
			className="absolute inset-x-0 bottom-full mb-2 flex flex-col overflow-hidden rounded-md border border-hairline bg-canvas-elevated p-1 shadow-[0_2px_2px_rgba(0,0,0,0.04),0_8px_16px_-4px_rgba(0,0,0,0.16)]"
		>
			{choices.map((mention) => (
				<MentionChoice
					key={mention.name}
					mention={mention}
					picked={mention === highlighted}
					onPick={onPick}
				/>
			))}
		</ul>
	);
}

function MentionChoice({
	mention,
	picked,
	onPick,
}: {
	mention: Mention;
	picked: boolean;
	onPick: (mention: Mention) => void;
}) {
	return (
		<li>
			<button
				type="button"
				aria-current={picked}
				className={cx(
					"flex w-full cursor-pointer items-baseline gap-2 rounded-sm px-2 py-1.5 text-start hover:bg-hairline-soft",
					{ "bg-hairline-soft": picked },
				)}
				onMouseDown={(event) => event.preventDefault()}
				onClick={() => onPick(mention)}
			>
				<span className="text-body-md font-medium text-link">@{mention.name}</span>
				<Detail detail={mention.detail} />
			</button>
		</li>
	);
}

// What a mention refers to, on one line, cut short with an ellipsis.
function Detail({ detail }: { detail: string | null }) {
	if (detail === null) return null;
	return <span className="min-w-0 truncate text-body-sm text-mute">{detail}</span>;
}

// The chips of the mentions attached, in the order picked, each naming what it refers to now (the
// tab's title, as the user moves between tabs), with a cross to take it off.
function Attached({
	offered,
	attached,
	onDetach,
}: {
	offered: Mention[];
	attached: string[];
	onDetach: (name: string) => void;
}) {
	const chips = offered.filter((mention) => attached.includes(mention.name));
	if (chips.length === 0) return null;
	return (
		<ul aria-label="Sent with the message" className="flex flex-wrap gap-1.5">
			{chips.map((mention) => (
				<li key={mention.name} className="flex max-w-full">
					<Chip label={chipLabel(mention)} onRemove={() => onDetach(mention.name)} />
				</li>
			))}
		</ul>
	);
}

// What a mention's chip says: what it refers to; its "@name" while that is not known.
//   { name: "page", detail: "Jane Doe | LinkedIn" } → "Jane Doe | LinkedIn"
//   { name: "page", detail: null }                  → "@page"
function chipLabel(mention: Mention): string {
	if (mention.detail === null) return `@${mention.name}`;
	return mention.detail;
}

// What goes with a message, as a small accent-blue pill: its label on one line, cut short with an
// ellipsis, and, in the box, a cross to take it off.
function Chip({ label, onRemove }: { label: string; onRemove?: () => void }) {
	return (
		<span className="flex min-w-0 items-center gap-1 rounded-full bg-link-soft py-0.5 ps-2.5 pe-1.5 text-body-sm text-link-deep">
			<span className="min-w-0 truncate" title={label}>
				{label}
			</span>
			<RemoveChip label={label} onRemove={onRemove} />
		</span>
	);
}

function RemoveChip({ label, onRemove }: { label: string; onRemove?: () => void }) {
	if (onRemove === undefined) return null;
	return (
		<button
			type="button"
			aria-label={`Remove ${label}`}
			className="flex size-4 shrink-0 cursor-pointer items-center justify-center rounded-full hover:bg-link/15"
			onClick={onRemove}
		>
			<X aria-hidden="true" className="size-3" />
		</button>
	);
}

// Sizes a text area to its text on every change, so it grows a line at a time as the user writes
// and shrinks back once the text is sent; its CSS `max-height` caps it, and past that it scrolls.
// The height is reset first, as `scrollHeight` never reports less than the current height.
// E.g. two lines of text: `auto` → 48px of content → height 48px; twenty lines: 480px → capped at
// 192px (`max-h-48`), scrolling.
function useGrow(input: React.RefObject<HTMLTextAreaElement | null>, text: string) {
	// biome-ignore lint/correctness/useExhaustiveDependencies: resizes whenever the text changes.
	useLayoutEffect(() => {
		const area = input.current;
		if (area === null) return;
		area.style.height = "auto";
		area.style.height = `${area.scrollHeight}px`;
	}, [input, text]);
}

// The round arrow that sends: ink when there is something to send, a faint circle otherwise.
const send = cva("flex size-8 items-center justify-center rounded-full transition-colors", {
	variants: {
		disabled: {
			true: "border border-hairline bg-canvas-elevated text-faint",
			false: "cursor-pointer bg-primary text-on-primary hover:bg-primary/85",
		},
	},
});

function SendButton({ disabled }: { disabled: boolean }) {
	return (
		<button
			type="submit"
			aria-label="Send"
			title="Send (Enter)"
			disabled={disabled}
			className={send({ disabled })}
		>
			<ArrowUp aria-hidden="true" className="size-4" />
		</button>
	);
}

function ChatSkeleton() {
	return (
		<div className="flex flex-1 flex-col gap-3 p-4">
			<Skeleton className="h-10 w-2/3 self-end" label="Loading the chat" />
			<Skeleton className="h-16 w-full" />
		</div>
	);
}
