// How long ago LinkedIn says something happened, as its pages write it under a notification
// (notifications.ts) or beside a comment (seen.ts): "now", "12m", "7h", "1d", "2w", "3mo", "1yr".

const MINUTE = 60 * 1000;
const DAY = 24 * 60 * MINUTE;
const UNITS = {
	s: 1000,
	m: MINUTE,
	h: 60 * MINUTE,
	d: DAY,
	w: 7 * DAY,
	mo: 30 * DAY,
	yr: 365 * DAY,
	y: 365 * DAY,
};

// How many milliseconds ago `said` is, as precise as LinkedIn says it ("1d" is any time between
// one and two days ago, read as one); null for words that are no time.
//
//   "now" → 0      "12m" → 720000      "1d" → 86400000      "3mo" → 90 days      "11 reactions" → null
export function ago(said: string): number | null {
	if (said === "now") return 0;
	const match = said.match(/^(\d+)(s|m|h|d|w|mo|yr|y)$/);
	const unit = match?.at(2);
	if (!match || unit === undefined || !isUnit(unit)) return null;
	return Number(match.at(1)) * UNITS[unit];
}

// How precise `said` is: the unit LinkedIn rounded it to, in milliseconds, a minute for "now";
// null for words that are no time.
//
//   "now" → 60000      "48m" → 60000      "3d" → 86400000      "2w" → 7 days      "11 reactions" → null
export function precisionOf(said: string): number | null {
	if (said === "now") return MINUTE;
	const unit = said.match(/^\d+(s|m|h|d|w|mo|yr|y)$/)?.at(1);
	if (unit === undefined || !isUnit(unit)) return null;
	return UNITS[unit];
}

function isUnit(unit: string): unit is keyof typeof UNITS {
	return unit in UNITS;
}
