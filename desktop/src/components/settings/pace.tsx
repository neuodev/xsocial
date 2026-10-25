import type { Pace } from "@/api";
import { Block } from "@/components/settings/card";
import { upcoming } from "@/format";

// The shortest gap between two parts before any limit stretches it, in minutes, as
// xsocial_core::pacing::MIN_GAP.
const BASE_MIN_GAP = 10;

// How LinkedIn's limits pace the user's account now, as a line of the Scheduling group: while
// LinkedIn has it paused, in the warning's ink; while its gaps are still stretched after one,
// muted; nothing at the base pace.
//
//   LinkedIn is limiting your account: nothing goes out until Sat 2:30 PM, and your queue moved
//   to after it. Then 20 to 40 minutes apart, at most 16 a day. Xsocial eases back on its own
//   as they go out.
export function PaceLine({ pace }: { pace: Pace }) {
	const words = paced(pace, upcoming);
	if (words === null) return null;
	const tone = pace.pausedUntil === null ? "text-mute" : "text-warning-deep";
	return (
		<Block>
			<p className={`text-body-sm ${tone}`}>{words}</p>
		</Block>
	);
}

// The line for `pace`, its pause's end said by `when` ("Sat 2:30 PM"); null at the base pace.
//
// | paused until | gaps   | most a day | line                                                      |
// | ------------ | ------ | ---------- | --------------------------------------------------------- |
// | none         | 10–20  | none       | none                                                      |
// | none         | 10–20  | 16         | none: the gaps are back, the ceiling only rises from here |
// | Sat 2:30 PM  | 20–40  | 16         | "LinkedIn is limiting your account: nothing goes out …"   |
// | none         | 20–40  | 16         | "Paced slower since LinkedIn limited your account: …"     |
export function paced(pace: Pace, when: (ms: number) => string): string | null {
	const stretched = pace.minGapMinutes > BASE_MIN_GAP;
	if (pace.pausedUntil === null && !stretched) return null;
	const rate = `${pace.minGapMinutes} to ${pace.maxGapMinutes} minutes apart${most(pace.mostADay)}`;
	const easing = "Xsocial eases back on its own as they go out.";
	if (pace.pausedUntil === null) {
		return `Paced slower since LinkedIn limited your account: ${rate}. ${easing}`;
	}
	const until = when(pace.pausedUntil);
	return `LinkedIn is limiting your account: nothing goes out until ${until}, and your queue moved to after it. Then ${rate}. ${easing}`;
}

// The most a day, after the gaps: ", at most 16 a day"; nothing without a ceiling.
function most(mostADay: number | null): string {
	if (mostADay === null) return "";
	return `, at most ${mostADay} a day`;
}
