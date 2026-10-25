import { REFERABLE_KINDS } from "@xsocial/common";
import { z } from "zod";

import { PLACES, type Place } from "@/components/spotlight/places";
import { isThing, type Thing } from "@/components/spotlight/things";

// What the spotlight opened last, Cloudflare-style, offered first when nothing is typed: pages
// and things alike (a lead, an idea), the latest first, kept across launches. Pure, so it is
// tested without a window.

// One recent: a page by its id ("content/ideas"), or a thing as it was found, its title and line
// kept so it shows without searching again. In the webview's storage as JSON:
//
//   { kind: "place", id: "content/ideas", title: "Ideas", detail: "Content" }
//   { kind: "lead", id: "l1", title: "Jane Doe", detail: "Founder at Acme" }
export const RecentSchema = z.strictObject({
	kind: z.enum(["place", ...REFERABLE_KINDS]),
	id: z.string(),
	title: z.string(),
	detail: z.string().nullable(),
});

export type Recent = z.infer<typeof RecentSchema>;

// The most kept.
export const MOST_RECENT = 5;

// A page as a recent.
export function recentOfPlace(place: Place): Recent {
	return { kind: "place", id: place.id, title: place.title, detail: place.detail };
}

// The recents after opening `opened`: it first, once (the same page or thing kept before it is
// dropped from where it was), at most MOST_RECENT.
//
//   [Leads, Ideas], Refs  → [Refs, Leads, Ideas]
//   [Leads, Ideas], Ideas → [Ideas, Leads]
export function recentAfter(recents: readonly Recent[], opened: Recent): Recent[] {
	const same = (one: Recent) => one.kind === opened.kind && one.id === opened.id;
	return [opened, ...recents.filter((one) => !same(one))].slice(0, MOST_RECENT);
}

// What a recent opens, read again: a page as it is now (one since removed, none); a thing as it
// was found (one since deleted still shows, its page saying it is gone; a kind the spotlight no
// longer finds, none).
export function opensOf(
	recent: Recent,
): { kind: "place"; place: Place } | { kind: "thing"; thing: Thing } | null {
	if (recent.kind === "place") {
		const place = PLACES.find((each) => each.id === recent.id);
		if (place === undefined) return null;
		return { kind: "place", place };
	}
	const found = { kind: recent.kind, id: recent.id, title: recent.title, detail: recent.detail };
	if (!isThing(found)) return null;
	return { kind: "thing", thing: found };
}
