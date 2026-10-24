import { IconButton, WhenPicker } from "@xsocial/ui";
import { CalendarClock, CalendarOff, Send } from "lucide-react";

import type { Draft, Sending } from "@/components/content/drafts/saving";

// The draft page's one primary action, at the bar's end, by where the post stands:
//
// | stands                 | the bar                                                       |
// | ---------------------- | ------------------------------------------------------------- |
// | a draft                | (Schedule ▾): a moment to send it at, or Publish now           |
// | not made yet           | the same, pressed once it has text and a channel              |
// | scheduled              | (⊘) (🗓▾)                                                      |
// | out, going out, failed | nothing: it can't be sent again                               |
//
// Scheduled, its two are icons, as the bar's others (Write, Preview, Delete), each named in its
// tooltip: Back to draft (a calendar struck out), and Reschedule (a calendar with a clock), the
// primary circle, opening the picker. When it goes out is a property (properties.tsx).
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
				<IconButton
					label="Back to draft"
					hint="Takes it off the schedule; it stays here as a draft."
					icon={<CalendarOff aria-hidden="true" />}
					onClick={() => send("draft")}
				/>
				<WhenPicker
					label="Reschedule"
					hint="Pick another moment, or publish it now."
					icon={<CalendarClock aria-hidden="true" />}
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
