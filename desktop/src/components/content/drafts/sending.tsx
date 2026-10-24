import { Button, WhenPicker } from "@xsocial/ui";
import { Send } from "lucide-react";

import type { Draft, Sending } from "@/components/content/drafts/saving";
import { date } from "@/format";

// The draft page's one primary action, at the bar's end, by where the post stands:
//
// | stands                 | the bar                                                       |
// | ---------------------- | ------------------------------------------------------------- |
// | a draft                | (Schedule ▾): a moment to send it at, or Publish now           |
// | not made yet           | the same, pressed once it has text and a channel              |
// | scheduled              | Goes out Oct 27, 2026, 9:00 AM  (Back to draft) (Reschedule ▾) |
// | out, going out, failed | nothing: it can't be sent again                               |
//
// Publish now goes back to where the page came from once Publora has it: the post is out.
export function SendActions({ draft, onBack }: { draft: Draft; onBack: () => void }) {
	const { saved } = draft;
	const ready = draft.written.content.trim() !== "" && draft.written.channels.length > 0;
	const now = async () => {
		if (await draft.send("now")) onBack();
	};
	const send = (sending: Sending) => {
		draft.send(sending);
	};
	if (saved !== null && saved.status === "scheduled" && saved.scheduledAt !== null) {
		return (
			<>
				<span className="text-body-sm text-faint">Goes out {date(saved.scheduledAt)}</span>
				<Button variant="ghost" onClick={() => send("draft")}>
					Back to draft
				</Button>
				<WhenPicker
					label="Reschedule"
					at={saved.scheduledAt}
					now={Date.now()}
					onPick={(at) => send({ at })}
				>
					<PublishNow onPress={now} />
				</WhenPicker>
			</>
		);
	}
	if (saved !== null && saved.status !== "draft") return null;
	return (
		<WhenPicker
			label="Schedule"
			at={null}
			now={Date.now()}
			disabled={!ready}
			onPick={(at) => send({ at })}
		>
			<PublishNow onPress={now} />
		</WhenPicker>
	);
}

// The picker's foot: out now, at Publora's time, instead of at a moment.
function PublishNow({ onPress }: { onPress: () => void }) {
	return (
		<button
			type="button"
			onClick={onPress}
			className="flex h-8 w-full cursor-pointer items-center gap-2 rounded-sm px-2 text-start text-body-md text-ink hover:bg-hairline-soft focus-visible:bg-hairline-soft focus-visible:outline-none"
		>
			<Send aria-hidden="true" className="size-4 text-mute" />
			Publish now
		</button>
	);
}
