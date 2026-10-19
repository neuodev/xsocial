// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";

import { viewersIn } from "@/viewers";

// When the page was read.
const NOW = 1_791_000_000_000;
const MINUTE = 60 * 1000;
const DAY = 24 * 60 * MINUTE;

// A viewer as LinkedIn's "Who's viewed your profile" page renders one, trimmed from
// tmp/profile-views.txt: classes, keys and pictures' addresses left out, the rest as it is.
function viewer({
	slug,
	name,
	degree = "• 2nd",
	headline,
	viewed,
}: {
	slug: string;
	name: string;
	degree?: string;
	headline?: string;
	viewed: string;
}): string {
	const shown = headline === undefined ? "" : `<div><p><span>${headline}</span></p></div>`;
	return `<div><a href="https://www.linkedin.com/in/${slug}/"><div><div><figure><img alt="${name}" src="x"></figure><div><div><div><p><span>${name}</span></p></div><p>${degree}</p></div><div>${shown}</div><p>${viewed}</p></div></div><div><p>9 mutual connections</p></div></div></a></div>`;
}

// The recruiters' summary, and a viewer LinkedIn keeps private: neither links to a profile.
const RECRUITERS =
	'<div><a href="https://www.linkedin.com/analytics/recruiter-views/"><p><span>3 recruiters viewed your profile</span></p><p>From Integrant, Inc. and other companies</p></a></div>';
const PRIVATE =
	"<div><p>Business Development Specialist in the Outsourcing and Offshoring Consulting industry from New York City Metropolitan Area</p><p>Viewed 3d ago</p></div>";

function page(...entries: string[]): string {
	return `<html><body><main>${entries.join('<hr role="presentation">')}</main></body></html>`;
}

describe("viewersIn", () => {
	it("reads each viewer with their profile, headline and about when, the page's latest first", () => {
		const html = page(
			viewer({
				slug: "mahmood-abd-el-aziz-ata-310b77147",
				name: "Mahmood Abd el aziz ata",
				degree: "• 3rd",
				headline: "مهندس في شركة املاك للاستشارات الهندسية",
				viewed: "Viewed 48m ago",
			}),
			RECRUITERS,
			viewer({
				slug: "ziad-khattab",
				name: "Ziad Khattab",
				headline: "EBU Solutions Architect &amp; Business Analyst @ e&amp;",
				viewed: "Viewed 1d ago",
			}),
			PRIVATE,
		);

		expect(viewersIn(html, NOW)).toEqual([
			{
				profile: "https://www.linkedin.com/in/mahmood-abd-el-aziz-ata-310b77147",
				headline: "مهندس في شركة املاك للاستشارات الهندسية",
				viewedAt: NOW - 48 * MINUTE,
				precision: MINUTE,
			},
			{
				profile: "https://www.linkedin.com/in/ziad-khattab",
				headline: "EBU Solutions Architect & Business Analyst @ e&",
				viewedAt: NOW - DAY,
				precision: DAY,
			},
		]);
	});

	it("reads a viewer whose page shows no headline", () => {
		const html = page(viewer({ slug: "sam", name: "Sam", viewed: "Viewed 2w ago" }));

		expect(viewersIn(html, NOW)).toEqual([
			{
				profile: "https://www.linkedin.com/in/sam",
				headline: null,
				viewedAt: NOW - 14 * DAY,
				precision: 7 * DAY,
			},
		]);
	});

	it("reads each viewer once, and none from a page without them", () => {
		const ziad = viewer({ slug: "ziad-khattab", name: "Ziad Khattab", viewed: "Viewed 1d ago" });

		expect(viewersIn(page(ziad, ziad), NOW)).toHaveLength(1);
		expect(viewersIn(page(RECRUITERS, PRIVATE), NOW)).toEqual([]);
	});
});
