import type { RefsToAdd } from "@/api";

// What a line typed or pasted in the Refs section saves as: a web address alone is a link, for
// the app to read; anything else is a text, a quote or a thought. Nothing for nothing typed.
//
// | typed                              | saved as                              |
// | ---------------------------------- | ------------------------------------- |
// | "https://acme.com/hiring"          | a link                                |
// | " acme.com/hiring "                | a link (the app reads it as https)    |
// | "Hire slowly, fire fast."          | a text                                |
// | "Read acme.com/hiring"             | a text: more than an address          |
// | "v1.2"                             | a text: no site has that name         |
// | "   "                              | nothing                               |
export function adding(typed: string): RefsToAdd | null {
	const words = typed.trim();
	if (words === "") return null;
	if (isAddress(words)) return { ...NONE, links: [{ url: words, note: null }] };
	return { ...NONE, texts: [{ text: words, url: null, note: null }] };
}

const NONE: RefsToAdd = { activities: [], links: [], texts: [], tagIds: [] };

// Whether `words` is a web address alone: with its scheme, or a site's name (a dot, then two
// letters or more) and maybe a path.
function isAddress(words: string): boolean {
	if (/\s/.test(words)) return false;
	if (/^https?:\/\/\S+$/i.test(words)) return true;
	return /^[\p{L}\p{N}-]+(\.[\p{L}\p{N}-]+)*\.\p{L}{2,}(?::\d+)?([/?#]\S*)?$/u.test(words);
}
