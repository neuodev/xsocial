import type { Referable, ReferableKind } from "@xsocial/common";

import type { Tab } from "@/components/navigation";

// What the spotlight (spotlight.tsx) finds beside the pages: the things the app keeps, as the
// agent's "@" finds them (`search_references`, src-tauri/src/state/references.rs). Pure, so how
// what is typed is read, and where each thing opens, are tested without a window.

// The kinds it finds: every one "@" does but the library's files, which have no page to open on.
export type ThingKind = Exclude<ReferableKind, "asset">;

// A thing found: an idea, a post, a lead, …, its title and a line saying more.
export type Thing = Referable & { kind: ThingKind };

// A kind searched alone, Cloudflare-style, by its name and a colon before the words ("leads:
// jane"): its kind, the name typed, its group's name, and what its tip says it does.
export type Scope = { kind: ThingKind; prefix: string; group: string; tip: string };

// The kinds, in the order their groups show.
export const SCOPES: readonly Scope[] = [
	{ kind: "lead", prefix: "leads", group: "Leads", tip: "Search leads" },
	{ kind: "idea", prefix: "ideas", group: "Ideas", tip: "Search ideas" },
	{ kind: "publication", prefix: "posts", group: "Posts", tip: "Search posts" },
	{ kind: "channel", prefix: "channels", group: "Channels", tip: "Search channels" },
	{ kind: "member", prefix: "members", group: "Members", tip: "Search the org's members" },
	{ kind: "setting", prefix: "settings", group: "Settings", tip: "Search your settings" },
	{ kind: "strategy", prefix: "strategy", group: "Strategy", tip: "Search the strategies" },
];

// What was typed, read: the kind it searches alone, when it starts with a kind's name and a
// colon, whatever their case; and the words to find.
//
// | typed          | scope | words         |
// | -------------- | ----- | ------------- |
// | `leads: jane`  | Leads | `jane`        |
// | `Leads:jane`   | Leads | `jane`        |
// | `posts:`       | Posts | ``            |
// | `leads jane`   | none  | `leads jane`  |
// | `notes: jane`  | none  | `notes: jane` |
export function typedOf(typed: string): { scope: Scope | null; words: string } {
	const split = /^\s*([a-z]+):(.*)$/is.exec(typed);
	const prefix = split?.at(1)?.toLowerCase();
	const rest = split?.at(2);
	const scope = SCOPES.find((each) => each.prefix === prefix);
	if (scope === undefined || rest === undefined) return { scope: null, words: typed.trim() };
	return { scope, words: rest.trim() };
}

// Whether a thing found is one the spotlight finds: of a kind it opens.
export function isThing(found: Referable): found is Thing {
	return SCOPES.some((scope) => scope.kind === found.kind);
}

// The things found, grouped by kind in SCOPES' order, each group in the order found; a kind with
// none left out.
//
//   [lead Jane, idea Hiring, lead Omar] → Leads: [Jane, Omar]; Ideas: [Hiring]
export function grouped(things: readonly Thing[]): { scope: Scope; things: Thing[] }[] {
	return SCOPES.map((scope) => ({
		scope,
		things: things.filter((thing) => thing.kind === scope.kind),
	})).filter((group) => group.things.length > 0);
}

// Where a thing opens that is no post, idea or lead (those open as their own page, showing.ts):
// a channel on Content › Channels; a member on Settings › Org; the strategy, or any part of one,
// on Content › Strategy; a setting on the page that holds it.
//
// | thing                     | opens                  |
// | ------------------------- | ---------------------- |
// | channel                   | Content › Channels     |
// | member                    | Settings › Org         |
// | strategy `voice.tone`     | Content › Strategy     |
// | setting `engine`          | Settings › AI          |
// | setting `instructions`    | Content › Strategy     |
// | setting `time-zone`       | Settings › Publishing  |
export function pageOfThing(thing: Thing): { tab: Tab; page: string } {
	if (thing.kind === "channel") return { tab: "content", page: "channels" };
	if (thing.kind === "member") return { tab: "settings", page: "org" };
	if (thing.kind === "setting") return settingPageOf(thing.id);
	return { tab: "content", page: "strategy" };
}

// The page holding a setting "@" names (SETTINGS in src-tauri/src/state/referable.rs): the
// user's instructions live in their strategy now; the AI's settings on Settings › AI; the limits
// and the time zone, which pace what is sent, on Settings › Publishing.
function settingPageOf(id: string): { tab: Tab; page: string } {
	if (id === "instructions") return { tab: "content", page: "strategy" };
	if (id === "limits" || id === "time-zone") return { tab: "settings", page: "publishing" };
	return { tab: "settings", page: "ai" };
}
