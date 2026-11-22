import { describe, expect, it } from "vitest";

import { computeArcs } from "@/meter";

describe("computeArcs", () => {
	it.each([
		[
			{ xsocial: 90, own: 44, limit: 200 },
			{ xsocialPercent: 45, ownPercent: 22 },
		],
		[
			{ xsocial: 150, own: 80, limit: 200 },
			{ xsocialPercent: 75, ownPercent: 25 },
		],
		[
			{ xsocial: 250, own: 10, limit: 200 },
			{ xsocialPercent: 100, ownPercent: 0 },
		],
		[
			{ xsocial: 1, own: 2, limit: 3 },
			{ xsocialPercent: 33.33, ownPercent: 66.67 },
		],
		[
			{ xsocial: 90, own: 44, limit: null },
			{ xsocialPercent: 0, ownPercent: 0 },
		],
	])("%o → %o", (counts, arcs) => {
		expect(computeArcs(counts)).toEqual(arcs);
	});
});
