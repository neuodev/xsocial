import { z } from "zod";

import { ago, precisionOf } from "@/ago";
import { leadUrl } from "@/linkedin";

// The people LinkedIn's "Who's viewed your profile" page (linkedin.com/analytics/profile-views/)
// lists, read from the page as rendered, so the app records the views of the leads among them
// (record.ts, `record_profile_views`) and the panel shows those leads (panel/viewers.tsx).
//
// LinkedIn names its CSS classes with generated hashes, so nothing here relies on a class. Each
// viewer is a link to their profile holding their picture, name, degree, headline and when:
//
//   <a href="https://www.linkedin.com/in/ziad-khattab/">
//     <figure><img alt="Ziad Khattab" …></figure>
//     <p><span>Ziad Khattab</span></p> <p>• 2nd</p>
//     <p><span>EBU Solutions Architect &amp; Business Analyst @ e&amp;</span></p>
//     <p>Viewed 1d ago</p>
//   </a>
//
// A viewer LinkedIn keeps private ("Business Development Specialist … from New York City"), the
// recruiters' summary and the ads link to no profile, and are passed over.

// A viewer as `record_profile_views` takes them (src-tauri/src/state.rs, `Viewer`): about when,
// reckoned back from when the page was read, and how precisely, the unit LinkedIn rounded to. A
// schema, as the service worker hears it from the page that reads it (offscreen.ts):
//
//   { profile: "https://www.linkedin.com/in/ziad-khattab",
//     headline: "EBU Solutions Architect & Business Analyst @ e&",
//     viewedAt: now - 86400000, precision: 86400000 }
export const ViewerSchema = z.strictObject({
	profile: z.string(),
	headline: z.string().nullable(),
	viewedAt: z.number(),
	precision: z.number(),
});
export type Viewer = z.infer<typeof ViewerSchema>;

// When a viewer viewed the profile, as the page says it: "Viewed 48m ago", "Viewed 1d ago".
const VIEWED = /^Viewed (\S+) ago$/;

// The viewer's degree beside their name: "• 2nd", "• 3rd+".
const DEGREE = /^•\s/;

// Every viewer the page lists with their profile, in its order (the latest first), each once,
// their time reckoned back from `now`, when the page was read.
//
//   viewersIn(<Ziad Khattab, "Viewed 1d ago">, now)
//   → [{ profile: "https://www.linkedin.com/in/ziad-khattab", headline: "EBU Solutions…",
//        viewedAt: now - 86400000, precision: 86400000 }]
//   viewersIn(<a private viewer, the recruiters' summary>, now) → []
export function viewersIn(html: string, now: number): Viewer[] {
	const page = new DOMParser().parseFromString(html, "text/html");
	const viewers = [...page.querySelectorAll('main a[href*="/in/"]')].flatMap((link) => {
		const viewer = readViewer(link, now);
		if (viewer === null) return [];
		return [viewer];
	});
	return viewers.filter(
		(viewer, index) => viewers.findIndex((other) => other.profile === viewer.profile) === index,
	);
}

// The viewer a link to a profile shows; null for any other link to a profile (a mutual
// connection's), which says no time.
function readViewer(link: Element, now: number): Viewer | null {
	const href = link.getAttribute("href");
	if (href === null || !URL.canParse(href, "https://www.linkedin.com")) return null;
	const profile = leadUrl(new URL(href, "https://www.linkedin.com").href);
	const paragraphs = [...link.querySelectorAll("p")].map(text).filter((words) => words !== "");
	const viewedIndex = paragraphs.findIndex((words) => VIEWED.test(words));
	const said = paragraphs.at(viewedIndex)?.match(VIEWED)?.at(1);
	if (profile === null || viewedIndex === -1 || said === undefined) return null;
	const before = ago(said);
	const precision = precisionOf(said);
	if (before === null || precision === null) return null;
	return {
		profile,
		headline: headlineOf(paragraphs.slice(0, viewedIndex), nameOf(link)),
		viewedAt: now - before,
		precision,
	};
}

// The viewer's headline: the last paragraph before when they viewed, unless that is their
// degree or their name, when the page shows no headline.
//
//   "Ziad Khattab", "• 2nd", "EBU Solutions Architect…" → "EBU Solutions Architect…"
//   "Ziad Khattab", "• 2nd"                             → null
function headlineOf(before: string[], name: string | null): string | null {
	const last = before.at(-1);
	if (last === undefined || DEGREE.test(last) || last === name) return null;
	return last;
}

// The viewer's name, as their picture is labelled.
function nameOf(link: Element): string | null {
	const label = link.querySelector("figure img[alt]")?.getAttribute("alt")?.trim();
	if (!label) return null;
	return label;
}

// An element's text as it reads, with runs of spaces and line breaks made one space.
function text(element: Element): string {
	return (element.textContent ?? "").replace(/\s+/g, " ").trim();
}
