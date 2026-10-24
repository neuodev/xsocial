import { type Arm, Calendar, type CalendarDay, Cross } from "@xsocial/ui";

import type { Profile } from "@/api";
import { Section } from "@/components/analytics/section";
import { activitiesText } from "@/components/profile/sentences";

// A lead's activities over the last year, a square a day as GitHub draws contributions, deeper
// blue on busier days; hovering a square says its day and count.
//
//   Their year (i)
//   11 activities in the last year.
//        Oct  Nov  Dec  …
//   Mon  ▢▢▣▢▢▢▢▢▢
//   Wed  ▢▢▢▢■▢▢▢▢                Less ▢▣▣■■ More
export function Year({ calendar }: { calendar: Profile["calendar"] }) {
	const days = calendarDays(calendar.days);
	const total = days.reduce((sum, day) => sum + day.count, 0);
	return (
		<Section
			title="Their year"
			look="open"
			help={`${activitiesText(total)} in the last year.`}
			notes={[
				"Each square is a day, Sunday at the top, in your time zone. The deeper the blue, the more activities they had that day, against their busiest day.",
				"Counts what Xsocial collected. Xsocial only collects what a run checks, so a day before they were added, or before a run reached them, shows as empty.",
			]}
		>
			<Calendar
				first={calendar.first}
				today={calendar.today}
				days={days}
				format={activitiesText}
				label={`Their activities each day over the last year: ${activitiesText(total)}`}
			/>
		</Section>
	);
}

// The calendar's days, their activities of either kind together.
//
// [{ date: "2026-10-12", posts: 1, comments: 2 }] → [{ date: "2026-10-12", count: 3 }].
export function calendarDays(days: Profile["calendar"]["days"]): CalendarDay[] {
	return days.map((day) => ({ date: day.date, count: day.posts + day.comments }));
}

// How important their activities are, as Claude judged them: a cross of the three levels, each
// arm reaching as far as its share, as GitHub draws a profile's activity overview.
//
//   How important their activities are (i)
//   Of their 11 activities, as Claude judged each.
//              27%  High
//                 │
//            ●────●────●
//   45% Low            18% Medium
export function Weight({ importance }: { importance: Profile["importance"] }) {
	const arms = armsOf(importance);
	const total = arms.reduce((sum, arm) => sum + arm.value, 0);
	return (
		<Section
			title="How important their activities are"
			look="open"
			help={weightHelp(total)}
			notes={[
				"Claude judges each activity as it writes its suggestion, by what you described for each level in Settings.",
				"Shares are of their activities Claude has judged, rounded to a whole percent. An activity whose suggestion is still being written, or failed to be written, has no importance yet, and is left out until it has one.",
			]}
		>
			<Arms arms={arms} />
		</Section>
	);
}

// The sentence under How important their activities are, `total` being their activities Claude
// judged: 11 → "Of their 11 activities, as Claude judged each."; 1 → "Of their 1 activity, …";
// 0 → "Claude hasn't judged any activity of theirs yet."
export function weightHelp(total: number): string {
	if (total === 0) return "Claude hasn't judged any activity of theirs yet.";
	return `Of their ${activitiesText(total)}, as Claude judged each.`;
}

// The cross; a line saying so before Claude has judged anything of theirs.
function Arms({ arms }: { arms: Arm[] }) {
	if (arms.every((arm) => arm.value === 0)) {
		return <p className="py-6 text-center text-body-md text-mute">Nothing judged yet.</p>;
	}
	return <Cross arms={arms} label="Their activities by importance" />;
}

// The cross's arms, the three levels clockwise from the top: High, Medium, Low. Activities not
// judged yet have no level, so no arm.
//
// { high: 2, medium: 3, low: 5, unjudged: 1 } → High 2, Medium 3, Low 5.
export function armsOf(importance: Profile["importance"]): Arm[] {
	return [
		{ name: "High", value: importance.high },
		{ name: "Medium", value: importance.medium },
		{ name: "Low", value: importance.low },
	];
}
