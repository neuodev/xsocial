import type { Chat } from "@xsocial/common";

import { dayOf } from "@/moments";

// The chats of one day, as the Agent screen lists them under its header: the day as a key
// ("2026-10-24"), its name ("Today"), and its chats, in the order given.
export type ChatDay = { key: string; label: string; chats: Chat[] };

const dayName = new Intl.DateTimeFormat(undefined, {
	weekday: "short",
	month: "short",
	day: "numeric",
});

const clockName = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });

// The chats by the day each was last written in, in the order given (the latest first, as the
// app lists them), each day named from `now` (`dayLabel`).
//
//   now Sat 24 Oct, 18:00; chats at 24 Oct 17:58, 24 Oct 9:00, 23 Oct 13:00, 20 Oct 9:00 →
//   Today (2) · Yesterday (1) · Tue, Oct 20 (1)
export function byDay(chats: Chat[], now: number): ChatDay[] {
	const days: ChatDay[] = [];
	for (const chat of chats) {
		const key = dayOf(chat.updatedAt);
		const found = days.find((day) => day.key === key);
		if (found !== undefined) found.chats.push(chat);
		else days.push({ key, label: dayLabel(chat.updatedAt, now), chats: [chat] });
	}
	return days;
}

// A day's name from `now`: "Today", "Yesterday", else the day ("Tue, Oct 20").
//
// | now           | at            | name        |
// | ------------- | ------------- | ----------- |
// | 24 Oct, 18:00 | 24 Oct, 00:10 | Today       |
// | 24 Oct, 00:05 | 23 Oct, 23:50 | Yesterday   |
// | 24 Oct, 18:00 | 20 Oct, 09:00 | Tue, Oct 20 |
function dayLabel(at: number, now: number): string {
	const today = new Date(now);
	const yesterday = new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1);
	if (dayOf(at) === dayOf(now)) return "Today";
	if (dayOf(at) === dayOf(yesterday.getTime())) return "Yesterday";
	return dayName.format(at);
}

// A moment's time of day, as the computer's locale writes it, for a row under its day's header:
// 24 Oct, 18:02 → "6:02 PM" in English (US), "18:02" in English (UK).
export function clockOf(at: number): string {
	return clockName.format(at);
}
