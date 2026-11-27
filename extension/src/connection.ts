import type { ConnectionState } from "@xsocial/common";
import { find } from "remeda";

// How the user is connected with the person whose LinkedIn profile is open (docs/warm.md, §5),
// read from the profile's top card as Chrome rendered it: 1st degree is `connected`, an invitation
// pending is `invited`, a 2nd or 3rd degree is `not-connected`. LinkedIn's labels change with its
// language and its classes with every release, so the reading rests on structure: where links
// lead (an invitation's `/preload/custom-invite/`, the profile itself, `/edit/intro/`) and the
// degree beside the name, never a button's words. What it cannot tell gives no reading at all,
// so an unknown never overwrites a known connection. The saved pages it is tested on are in
// fixtures/header/.

/**
 * What a profile's top card shows of the user's connection with its person, gathered in the
 * page by `gatherConnectionClues` for `decideConnectionState`.
 */
export type ConnectionClues = {
	/** Whether it is the user's own profile: it offers "Edit intro", a link to `/edit/intro/`. */
	isOwnProfile: boolean;
	/** The degree beside the name, as shown: "· 2nd"; null when none shows. */
	degree: string | null;
	/** Whether it offers Connect: a link to LinkedIn's invitation, `/preload/custom-invite/`. */
	canInvite: boolean;
	/**
	 * Whether it shows Pending: a link with words leading to the profile itself, which withdraws
	 * the invitation ("Pending" in English). The profile's other links to itself, its photo and
	 * its notifications' bell, have no words.
	 */
	isPending: boolean;
};

/**
 * Gathers the clues of the profile at `profilePath` ("/in/jane-doe/") from its top card as the
 * page shows it now; null when the page shows no top card, or the top card of another profile
 * (LinkedIn changes the address before it redraws the page).
 *
 * Run in the tab by `chrome.scripting` (in the extension's isolated world, reading the DOM only)
 * and in the tests on the saved pages, so it reaches nothing outside itself: no constant or
 * helper of this module, only `document` and the DOM's own API.
 *
 * Of the degrees after the name, LinkedIn renders one it hides beside the one it shows ("· 1st"
 * and "· 2nd"): the one shown counts, as Chrome sees it (`checkVisibility`); where it cannot tell
 * (a test's page has no styles), the one LinkedIn leaves bare, the other being wrapped in a
 * `display: contents` element (`data-display-contents`). In Arabic, the degree is in words, its
 * dot another ("• من الدرجة الثانية"), and LinkedIn wraps text in direction marks, taken out.
 *
 * The name may itself be a link to the profile (opening a dialog): its words are no Pending.
 */
export function gatherConnectionClues(profilePath: string): ConnectionClues | null {
	const topCard = document.querySelector("main section section");
	const heading = topCard?.querySelector("h1, h2");
	if (!topCard || !heading) return null;
	// A path without its last slash, lower-cased with its escapes, so "/in/Jane-Doe/",
	// "/in/jane-doe" and "/in/%d8%b3" against "/in/%D8%B3" name the same profile.
	const normalizePath = (path: string) => path.replace(/\/$/, "").toLowerCase();
	const shownProfilePath = normalizePath(profilePath);
	const links = [...topCard.querySelectorAll("a")];
	const linksToProfile = links.filter((link) => normalizePath(link.pathname) === shownProfilePath);
	if (linksToProfile.length === 0) return null;

	/**
	 * Reads an element's words as shown, its direction marks (U+200E, U+200F, U+2066 to U+2069)
	 * taken out and its spaces made one: "‏• من الدرجة الثانية" → "• من الدرجة الثانية".
	 */
	const readShownWords = (element: HTMLElement) =>
		element.innerText.replace(/[‎‏⁦-⁩]/g, "").replace(/\s+/g, " ").trim();

	/** Finds the degree shown beside the name, "· 2nd"; null when none shows. */
	const findShownDegree = (): string | null => {
		// The name's block: the nearest element around the heading that holds paragraphs too.
		let nameBlock = heading.parentElement;
		while (nameBlock && !nameBlock.querySelector("p")) nameBlock = nameBlock.parentElement;
		if (!nameBlock) return null;
		// A degree is a paragraph opening with a dot and a word: "· 1st", "• من الدرجة الثانية".
		const shownDegrees = [...nameBlock.querySelectorAll("p")].filter(
			(paragraph) =>
				/^[·•]\s*\S/.test(readShownWords(paragraph)) && paragraph.checkVisibility() !== false,
		);
		const bareDegree = shownDegrees.find(
			(paragraph) => !paragraph.parentElement?.hasAttribute("data-display-contents"),
		);
		const shownDegree = bareDegree ?? shownDegrees.at(0);
		if (shownDegree === undefined) return null;
		return readShownWords(shownDegree);
	};

	return {
		isOwnProfile: links.some((link) => link.pathname.endsWith("/edit/intro/")),
		degree: findShownDegree(),
		canInvite: links.some((link) => link.pathname.startsWith("/preload/custom-invite/")),
		isPending: linksToProfile.some(
			(link) => !link.contains(heading) && readShownWords(link) !== "",
		),
	};
}

/** A degree's number in its text: a Latin or Arabic-Indic digit from 1 to 3. */
const DEGREE_DIGIT = /[1-3١-٣]/;

/** Each Arabic-Indic digit's number. */
const NUMBER_BY_ARABIC_DIGIT: Record<string, number> = { "١": 1, "٢": 2, "٣": 3 };

/**
 * Each Arabic ordinal LinkedIn writes a degree in ("من الدرجة الأولى", of the first degree), and
 * its number. Pairs of quoted words rather than a record's keys, so the right-to-left words show
 * in order in an editor, and no formatter strips their quotes.
 */
const ARABIC_ORDINALS = [
	{ ordinal: "الأولى", degree: 1 },
	{ ordinal: "الثانية", degree: 2 },
	{ ordinal: "الثالثة", degree: 3 },
] as const;

/**
 * Reads the degree beside the name as its number: "· 1st" → 1, "· 3rd+" → 3,
 * "• من الدرجة الثانية" → 2; null for none, or for words it knows no number in.
 */
export function readDegree(degree: string | null): number | null {
	if (degree === null) return null;
	const digit = DEGREE_DIGIT.exec(degree)?.at(0);
	if (digit !== undefined) return NUMBER_BY_ARABIC_DIGIT[digit] ?? Number(digit);
	const arabicOrdinal = find(ARABIC_ORDINALS, (entry) => degree.includes(entry.ordinal));
	if (arabicOrdinal === undefined) return null;
	return arabicOrdinal.degree;
}

/**
 * Decides the connection from the clues, in this order, the first that holds winning:
 *
 * | clues                                  | state           |
 * | -------------------------------------- | --------------- |
 * | one's own profile                      | none            |
 * | Pending shown                          | `invited`       |
 * | 1st degree                             | `connected`     |
 * | Connect shown                          | `not-connected` |
 * | 2nd or 3rd degree, neither shown       | `not-connected` |
 * | anything else (a layout it doesn't know) | none          |
 *
 * A 3rd-degree profile keeps Connect in its More menu, unrendered until opened: its degree tells.
 */
export function decideConnectionState(clues: ConnectionClues): ConnectionState | null {
	if (clues.isOwnProfile) return null;
	if (clues.isPending) return "invited";
	const degreeNumber = readDegree(clues.degree);
	if (degreeNumber === 1) return "connected";
	if (clues.canInvite) return "not-connected";
	if (degreeNumber !== null) return "not-connected";
	return null;
}
