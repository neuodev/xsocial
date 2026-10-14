import type { ChatView, Message } from "@xsocial/common";
import { ArrowUp } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";

import { attempt, useLoad, useSource } from "@/agent/source";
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

	async function send(text: string) {
		return attempt(source, async () => {
			const chat = await source.startChat();
			await source.sendMessage({ chatId: chat.id, text, proposalId });
			onStarted(chat.id);
		});
	}

	return (
		<>
			<div className="flex flex-1 flex-col justify-end gap-2 overflow-y-auto p-4">
				<Opening proposalId={proposalId} onPick={send} />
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

	async function send(text: string) {
		return attempt(source, () => source.sendMessage({ chatId, text, proposalId: null }));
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
// the card of the proposal it carries; a tool the agent called as a line with its status, which
// opens to what it was given, and the card of the proposal it read or rewrote; the agent's answer
// as formatted Markdown; why it could not answer in the error red. Text in any language lays
// itself out.
function Bubble({ message }: { message: Message }) {
	if (message.role === "user") {
		return (
			<div className="flex flex-col gap-2">
				<Carried proposalId={message.proposalId} />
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
function Composer({
	draft,
	answering,
	onSend,
}: {
	draft: string;
	answering: boolean;
	onSend: (text: string) => Promise<boolean>;
}) {
	const [text, setText] = useState(draft);
	const input = useRef<HTMLTextAreaElement>(null);
	const empty = text.trim() === "";
	useGrow(input, text);

	async function send() {
		if (empty || answering) return;
		if (await onSend(text)) setText("");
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

	// One soft box with a hairline edge, the same focused or not, the text area borderless and
	// outline-free inside it and the send button in its bottom corner. The text area grows with
	// its lines up to `max-h-48` (12rem, about eight lines), then scrolls.
	return (
		<form
			className="m-3 flex cursor-text flex-col gap-2 rounded-lg border border-hairline bg-hairline-soft p-3"
			onMouseDown={focusInput}
			onSubmit={(event) => {
				event.preventDefault();
				send();
			}}
		>
			<textarea
				ref={input}
				aria-label="Message the Xsocial agent"
				dir="auto"
				rows={2}
				value={text}
				placeholder="Reply…"
				onChange={(event) => setText(event.currentTarget.value)}
				onKeyDown={(event) => {
					if (event.key !== "Enter" || event.shiftKey) return;
					event.preventDefault();
					send();
				}}
				className="max-h-48 min-w-0 resize-none overflow-y-auto bg-transparent text-body-md text-ink outline-none placeholder:text-faint"
			/>
			<div className="flex items-center justify-end">
				<SendButton disabled={empty || answering} />
			</div>
		</form>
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
function SendButton({ disabled }: { disabled: boolean }) {
	const colors = disabled
		? "bg-canvas-elevated text-faint border border-hairline"
		: "cursor-pointer bg-primary text-on-primary hover:bg-primary/85";
	return (
		<button
			type="submit"
			aria-label="Send"
			title="Send (Enter)"
			disabled={disabled}
			className={`flex size-8 items-center justify-center rounded-full transition-colors ${colors}`}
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
