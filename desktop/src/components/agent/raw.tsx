import { type ChatId, ChatIdSchema } from "@xsocial/common";
import { Dialog, IconButton, Json, Skeleton } from "@xsocial/ui";
import { Braces } from "lucide-react";
import { useState } from "react";

import { api, type Message } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Message as Turn } from "@/components/proposals/transcript";
import { useAdvanced } from "@/hooks/advanced";
import { useCommand } from "@/hooks/command";

// A chat's messages as the app keeps them, behind a small button in the agent's header, as a
// proposal's transcript is (proposals/transcript.tsx): each message whole, as JSON, its text with
// the references' markers (`@[Why we hire slowly](idea:i1)`), the snapshots it carries, a tool
// call's input and output. Only with the advanced setting on (Settings, then Advanced); nothing
// otherwise. Its dialog opens over the agent, which floats above the window's own (dialog.tsx,
// `layer`).
//
//   USER · 6:02 PM
//   ┌───────────────────────────────────────────┐
//   │ ▾ { id, role: "user", text: "@[Why…", … } │
//   └───────────────────────────────────────────┘
//   TOOL · draft_publication · done
//   ┌───────────────────────────────────────────┐
//   │ ▾ { …, toolInput: {…}, attachments: […] } │
//   └───────────────────────────────────────────┘
export function RawMessages({ chatId }: { chatId: string }) {
	const advanced = useAdvanced();
	const [open, setOpen] = useState(false);
	if (!advanced) return null;
	return (
		<>
			<IconButton
				label="Raw messages"
				hint="This chat's messages as the app keeps them, as JSON."
				icon={<Braces aria-hidden="true" className="size-4" />}
				onClick={() => setOpen(true)}
			/>
			<Dialog
				open={open}
				onOpenChange={setOpen}
				layer="agent"
				title="Raw messages"
				description="This chat's messages as the app keeps them: what you wrote, each tool the agent called with what it was given and returned, and its answers."
			>
				<Body chatId={ChatIdSchema.parse(chatId)} />
			</Dialog>
		</>
	);
}

/**
 * The chat's messages, read when the dialog opens. Its id is branded where it enters the window:
 * the agent's UI (packages/ui's `AgentSource`) passes `RawMessages` a plain string.
 */
function Body({ chatId }: { chatId: ChatId }) {
	const [chat] = useCommand(() => api.chat(chatId), chatId, { topics: ["chats"] });
	if (chat.state === "loading") return <BodySkeleton />;
	if (chat.state === "failed") return <Unavailable what="the messages" />;
	if (chat.data === null) return <p className="text-body-md text-mute">This chat was deleted.</p>;
	if (chat.data.messages.length === 0) {
		return <p className="text-body-md text-mute">No messages yet.</p>;
	}
	return (
		<div className="flex flex-col gap-3">
			{chat.data.messages.map((message) => (
				<RawMessage key={message.id} message={message} />
			))}
		</div>
	);
}

// One message under who it is from, the transcript's way, whole as a tree, its first level open.
function RawMessage({ message }: { message: Message }) {
	return (
		<Turn from={SENDERS[message.role]} detail={detailOf(message)} failed={failed(message)}>
			<Json value={message} open={1} />
		</Turn>
	);
}

// Who each role is in a transcript: the agent's answer, why it could not answer, and the summary
// it compacted the chat to, are the assistant's.
const SENDERS: Record<Message["role"], "User" | "Assistant" | "Tool"> = {
	user: "User",
	claude: "Assistant",
	error: "Assistant",
	tool: "Tool",
	compaction: "Assistant",
};

const clock = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });

// What follows who it is from: a tool call's name and how it went, any other's time.
//
//   tool draft_publication, done  → "draft_publication · done"
//   user at 18:02                 → "6:02 PM"
function detailOf(message: Message): string {
	if (message.role === "tool" && message.toolStatus !== null) {
		return `${message.text} · ${message.toolStatus}`;
	}
	return clock.format(message.createdAt);
}

// Whether it says something went wrong: why the agent could not answer, or a tool that failed.
function failed(message: Message): boolean {
	return message.role === "error" || message.toolStatus === "failed";
}

function BodySkeleton() {
	return (
		<div className="flex flex-col gap-2">
			<Skeleton className="h-10 w-full" label="Loading the messages" />
			<Skeleton className="h-10 w-full" />
			<Skeleton className="h-10 w-full" />
		</div>
	);
}
