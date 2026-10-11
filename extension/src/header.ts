import { safeAsync } from "@xsocial/common";

import { type Seen, unseen } from "@/desktop";
import { nameFromTitle } from "@/linkedin";

// What a LinkedIn profile page's header says about its person, so a lead added from it has their
// name, headline and location before the first run. Read from the rendered page, which LinkedIn
// draws with generated class names ("gflkzy gflkx0") that change with every release, so nothing
// here relies on a class. It relies on what the header means instead: the first section of
// `<main>` holds the name as a heading, then paragraph by paragraph:
//
//   <h2>Ahmed Ghait</h2>
//   <p>I build the durable systems AI runs on — Systems Architect at Aguru AI</p>  ← headline
//   <p>El Sheikh Zaid, Al Jizah, Egypt</p>                                         ← location
//   <p>·</p> <a>Contact info</a> <p>4,676 followers</p> <p>·</p> <p>500+ connections</p>

// The raw strings `read` takes from the page, for `details` to make sense of.
export type Header = {
	// The tab's title, "Ahmed Ghait | LinkedIn".
	title: string;
	// The first heading of the header; null when there is none.
	heading: string | null;
	// The header's paragraphs after the heading, in order, their spaces made one.
	lines: string[];
};

export type Details = { name: string; headline: string | null; location: string | null };

// What the header says about the person; null when it does not show the person the tab is on.
//
// LinkedIn changes the address and the title before it redraws the page, so for a moment the
// header still shows the profile before; the app keeps the first details it is given, so a
// header only counts once its name is the title's.
//
//   title "Ahmed Ghait | LinkedIn", heading "Ahmed Ghait",
//   lines ["I build … at Aguru AI", "El Sheikh Zaid, Al Jizah, Egypt", "·", "4,676 followers"]
//     → { name: "Ahmed Ghait", headline: "I build … at Aguru AI",
//         location: "El Sheikh Zaid, Al Jizah, Egypt" }
//   the same, heading "Someone Else" (the profile before)        → null
//   the same, lines ["I build …"] (no location)                  → location null
export function details(header: Header): Details | null {
	const name = nameFromTitle(header.title);
	if (name === null || header.heading !== name) return null;
	const [headline, location] = about(header.lines);
	return { name, headline: headline ?? null, location: location ?? null };
}

// The lines about the person: those before the header's links and counts ("Contact info",
// "4,676 followers", "500+ connections"), separators left out. So a profile without a location
// gives one line, not "Contact info" as its place.
//
//   ["I build …", "El Sheikh Zaid, Egypt", "·", "Contact info", "4,676 followers"]
//     → ["I build …", "El Sheikh Zaid, Egypt"]
//   ["I build …", "·", "Contact info"] → ["I build …"]
function about(lines: string[]): string[] {
	const end = lines.findIndex((line) => line === "Contact info" || COUNT.test(line));
	const before = end === -1 ? lines : lines.slice(0, end);
	return before.filter((line) => line !== "" && line !== "·");
}

const COUNT = /^[\d,.+]+[KM]? (followers?|connections?)$/;

// The profile in tab `tabId` to add, with what its header shows now; with only the name from the
// tab's title when the header cannot be read or still shows the profile before.
//
//   header read           → { profile, name: "Ahmed Ghait", headline: "I build …", location: "…", pictureUrl: null }
//   header not read yet   → { profile, name: "Ahmed Ghait", headline: null, location: null, pictureUrl: null }
export async function seenOn(
	tabId: number,
	profile: string,
	title: string | undefined,
): Promise<Seen> {
	const header = await read(tabId);
	const found = header === null ? null : details(header);
	if (found !== null) return { profile, ...found, pictureUrl: null };
	return { ...unseen(profile), name: title === undefined ? null : nameFromTitle(title) };
}

// Reads the header of the profile in tab `tabId` as it is now: a function run in the extension's
// isolated world, which only reads the DOM, as snapshot.ts does. It cannot reach this module's
// helpers, so it gathers the raw strings for `details`. Null when the tab is not on LinkedIn or
// has closed, or the page has no header yet.
export async function read(tabId: number): Promise<Header | null> {
	const injected = await safeAsync(() =>
		chrome.scripting.executeScript({
			target: { tabId },
			func: () => {
				const section = document.querySelector("main section");
				const heading = section?.querySelector("h1, h2");
				if (!section || !heading) return null;
				const text = (element: Element) => (element.textContent ?? "").replace(/\s+/g, " ").trim();
				const lines = [...section.querySelectorAll("p")]
					.filter((p) => heading.compareDocumentPosition(p) & Node.DOCUMENT_POSITION_FOLLOWING)
					.map(text);
				return { title: document.title, heading: text(heading), lines };
			},
		}),
	);
	if (injected.errored()) return null;
	const header = injected.unwrap().at(0)?.result;
	if (!header) return null;
	return header;
}
