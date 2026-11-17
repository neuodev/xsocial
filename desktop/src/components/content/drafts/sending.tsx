import { IconButton, WhenPicker } from "@xsocial/ui";
import { CalendarClock, CalendarOff, CalendarPlus, Send } from "lucide-react";

import type { Draft, Sending } from "@/components/content/drafts/saving";

/**
 * The draft page's one primary action, at the bar's end, by where the post stands:
 *
 * | stands                 | the bar                                                       |
 * | ---------------------- | ------------------------------------------------------------- |
 * | a draft                | (🗓 Schedule ▾): a moment to send it at, or Publish now        |
 * | not made yet           | the same, pressed once it has text and a channel              |
 * | scheduled              | (⊘) (🗓 Reschedule ▾)                                          |
 * | out, going out, failed | nothing: it can't be sent again                               |
 *
 * Schedule (a calendar with a plus) and Reschedule (a calendar with a clock), the page's primary
 * action, are the labelled primary pill, opening the picker; Back to draft (a calendar struck
 * out) is an icon, as the bar's others (Write, Preview, Delete), named in its tooltip. When it
 * goes out is a property (properties.tsx). Neither picker opens while files upload, so a post
 * never goes out without them.
 *
 * Publish now goes back to where the page came from once Publora has it: the post is out.
 */
export function SendActions({
	draft,
	uploading,
	onBack,
}: {
	draft: Draft;
	/** Whether any of the draft's files is still on its way. */
	uploading: boolean;
	onBack: () => void;
}) {
	const { saved } = draft;
	const written = draft.written.content.trim() !== "" && draft.written.channels.length > 0;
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
					hint={rescheduleHint(uploading)}
					icon={<CalendarClock aria-hidden="true" />}
					at={saved.scheduledAt}
					now={Date.now()}
					disabled={uploading}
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
			hint={scheduleHint({ written, uploading })}
			icon={<CalendarPlus aria-hidden="true" />}
			at={null}
			now={Date.now()}
			disabled={!written || uploading}
			onPick={(at) => send({ at })}
		>
			<PublishNow onPress={now} />
		</WhenPicker>
	);
}

/** What waits for files says in a picker's tooltip. */
const UPLOADING_HINT = "Wait for the files to finish uploading.";

/** What Schedule's tooltip says under its name: what it opens, or what it waits for. */
function scheduleHint({ written, uploading }: { written: boolean; uploading: boolean }): string {
	if (!written) return "Write something and pick a channel first.";
	if (uploading) return UPLOADING_HINT;
	return "Pick a moment to send it at, or publish it now.";
}

/** What Reschedule's tooltip says under its name: what it opens, or what it waits for. */
function rescheduleHint(uploading: boolean): string {
	if (uploading) return UPLOADING_HINT;
	return "Pick another moment, or publish it now.";
}

/** The picker's foot: out now, at Publora's time, instead of at a moment. */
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
