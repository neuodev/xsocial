import { leadUrl } from "@/linkedin";

// The people on a page of LinkedIn's people search, read from the page's rendered HTML (a
// `snapshot`), so the panel can add them as leads in bulk.
//
// LinkedIn renders the results on its server and names its CSS classes with generated hashes
// ("gfllq5 gfljps") that change with every release, so nothing here relies on a class. It relies
// on what the page means instead: each result is a `role="listitem"` inside `<main>`, and reads,
// paragraph by paragraph:
//
//   <a href="https://www.linkedin.com/in/jane-doe/"><figure>…picture…</figure></a>
//   <p><a href="https://www.linkedin.com/in/jane-doe/">Jane Doe</a> • 2nd</p>   ← name
//   <p>Technical Recruiter at Acme</p>                                         ← headline
//   <p>Cairo, Egypt</p>                                                        ← location
//   <p><a href="…/in/john/">John</a>, <a …>Sam</a> & 12 other mutual connections</p>
//   <p>· <a href="/search/…">3,120 followers</a></p>
//
// The first link to a profile in a result is its person's: links to the mutual connections come
// later, and links deeper into the profile ("/in/jane-doe/opportunities/…") are not profiles.

export type Person = {
	// In the app's form (`leadUrl`), so it matches a lead's `linkedinUrl` as it is.
	profile: string;
	// Null when the result shows no name; the panel falls back to the profile's address.
	name: string | null;
	headline: string | null;
	location: string | null;
	// Absent until LinkedIn has loaded the picture into the page.
	picture: string | null;
};

// Every person in the page's results, in the page's order, each once.
//
//   searchResults("<main><div role=listitem>…jane-doe…</div><div role=listitem>…john…</div></main>")
//   → [{ profile: "https://www.linkedin.com/in/jane-doe", name: "Jane Doe", … },
//      { profile: "https://www.linkedin.com/in/john", … }]
//   searchResults("<main>No results found</main>") → []
export function searchResults(html: string): Person[] {
	const page = new DOMParser().parseFromString(html, "text/html");
	const people = [...page.querySelectorAll('main [role="listitem"]')].flatMap((card) => {
		const person = readCard(card);
		if (!person) return [];
		return [person];
	});
	return people.filter(
		(person, index) => people.findIndex((other) => other.profile === person.profile) === index,
	);
}

// The person in one result; null for a result that links to no profile, such as an ad or a
// member LinkedIn hides as "LinkedIn Member".
function readCard(card: Element): Person | null {
	const profile = [...card.querySelectorAll("a")].map(linkedProfile).find((url) => url !== null);
	if (!profile) return null;
	const paragraphs = [...card.querySelectorAll("p")].filter((p) => text(p) !== "");
	const nameIndex = paragraphs.findIndex((p) => linksTo(p, profile));
	const [headline, location] = details(paragraphs, nameIndex);
	return {
		profile,
		name: name(card, paragraphs.at(nameIndex), profile),
		headline: headline ?? null,
		location: location ?? null,
		picture: picture(card),
	};
}

// The headline and the location: the paragraphs after the name, up to the first that holds a
// link (the mutual connections, the followers). None when the name was not found.
//
//   name, "Recruiter", "Cairo", "John & 12 other mutual connections" → ["Recruiter", "Cairo"]
//   name, "Recruiter", "John & 12 other mutual connections"          → ["Recruiter"]
function details(paragraphs: Element[], nameIndex: number): string[] {
	if (nameIndex === -1) return [];
	const following = paragraphs.slice(nameIndex + 1);
	const linked = following.findIndex((p) => p.querySelector("a") !== null);
	if (linked === -1) return following.slice(0, 2).map(text);
	return following.slice(0, Math.min(linked, 2)).map(text);
}

// The person's name: the text of the link to their profile in the name's paragraph, which
// leaves out the connection degree beside it ("Jane Doe • 2nd" → "Jane Doe"), else the label
// LinkedIn gives their picture.
//
// The paragraph can hold an empty link to the profile before the name's: LinkedIn nests the
// name's link inside the result's, which HTML does not allow, so the browser closes the outer
// one and leaves an empty copy of it there.
function name(card: Element, paragraph: Element | undefined, profile: string): string | null {
	const linked = [...(paragraph?.querySelectorAll("a") ?? [])]
		.filter((a) => linkedProfile(a) === profile)
		.map(text)
		.find((words) => words !== "");
	if (linked) return linked;
	const label = card.querySelector("figure[aria-label]")?.getAttribute("aria-label")?.trim();
	if (label) return label;
	return null;
}

// The first picture LinkedIn has loaded into the result, which is the person's own: the mutual
// connections' small pictures come after it.
function picture(card: Element): string | null {
	const source = card.querySelector('img[src^="https://"]')?.getAttribute("src");
	if (!source) return null;
	return source;
}

// The profile a link opens, in the app's form; null for a link anywhere else, including deeper
// into a profile. Relative links are LinkedIn's own.
//
//   href "https://www.linkedin.com/in/jane-doe/"                 → "https://www.linkedin.com/in/jane-doe"
//   href "/in/jane-doe/opportunities/hiring-opportunities/view/" → null
//   href "/search/results/people/?network=…"                     → null
function linkedProfile(link: Element): string | null {
	const href = link.getAttribute("href");
	if (href === null || !URL.canParse(href, "https://www.linkedin.com")) return null;
	const url = new URL(href, "https://www.linkedin.com");
	if (!/^\/in\/[^/]+\/?$/.test(url.pathname)) return null;
	return leadUrl(url.href);
}

function linksTo(element: Element, profile: string): boolean {
	return [...element.querySelectorAll("a")].some((a) => linkedProfile(a) === profile);
}

// An element's text as it reads, with runs of spaces and line breaks made one space.
function text(element: Element): string {
	return (element.textContent ?? "").replace(/\s+/g, " ").trim();
}
