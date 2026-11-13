import type { Attachment } from "@xsocial/common";
import { useLatest } from "@xsocial/ui";
import { createContext, useContext, useEffect } from "react";
import { z } from "zod";

// Showing a post, an idea or a lead from anywhere in the window, its card in the agent's chat and
// the spotlight among them (components/agent/source.ts, `open`; spotlight/spotlight.tsx): the
// window opens on the page that lists it, then on the post's own page, the idea's page in the
// board's place, or the lead's profile.
//
//   a draft's card pressed      → Content › Drafts › "Hiring is a team sport."
//   a published post's card     → Content › Published › its page, with how it did
//   an idea's card              → Content › Ideas › Why we hire slowly, its page
//   a lead found in the spotlight → Leads › Jane Doe
//   an idea's issue pressed       → Work › All issues › #42, its page
//
// The agent's source is no component, so it asks with an event on the window (`request`); the
// window's root hears it (`useShowRequests`), moves to the page and holds what to show until
// that page, mounted or already open, takes it (`useShowing`).

// What to show, and the page it is on: one of Content's, Leads (`leads`), or Work's All issues
// (`all`).
export type Shown = z.infer<typeof ShownSchema>;

const SHOW = "xsocial-show";

const ShownSchema = z.strictObject({
	kind: z.enum(["idea", "publication", "lead", "issue"]),
	id: z.string(),
	page: z.enum(["ideas", "drafts", "scheduled", "published", "leads", "all"]),
});

// A post's status, as Publora gives it.
type PostStatus = Extract<Attachment, { kind: "publication" }>["status"];

// Asks the window to show `shown`, on its page.
export function request(shown: Shown) {
	window.dispatchEvent(new CustomEvent(SHOW, { detail: shown }));
}

// Asks the window to show `attachment`'s original, on the page that lists it as it stood: an
// idea's or a post's; anything else has no page of Content's to open on, so nothing.
export function show(attachment: Attachment) {
	if (attachment.kind !== "idea" && attachment.kind !== "publication") return;
	request({ kind: attachment.kind, id: attachment.id, page: pageOf(attachment) });
}

// The Content page that lists a post where it stood, or the Ideas board for an idea.
//
// | what                                   | page      |
// | -------------------------------------- | --------- |
// | an idea                                | ideas     |
// | a draft                                | drafts    |
// | scheduled, or going out                | scheduled |
// | published, partly published, or failed | published |
export function pageOf(
	attachment: Extract<Attachment, { kind: "idea" | "publication" }>,
): Shown["page"] {
	if (attachment.kind === "idea") return "ideas";
	return postPageOf(attachment.status);
}

// The Content page that lists a post of `status`, as `pageOf` says.
export function postPageOf(status: PostStatus): Shown["page"] {
	if (status === "draft") return "drafts";
	if (["scheduled", "pending", "processing"].includes(status)) return "scheduled";
	return "published";
}

// The module a page shown on is in: Leads for its own list (`leads`), Work for `all`, Content
// for the others.
//
//   "leads" → { leads, leads }; "all" → { work, all }; "drafts" → { content, drafts }
export function whereShown(page: Shown["page"]): {
	screen: "leads" | "content" | "work";
	page: string;
} {
	if (page === "leads") return { screen: "leads", page };
	if (page === "all") return { screen: "work", page };
	return { screen: "content", page };
}

// Calls `onShow` with each request to show something, for the window's root to move to its page.
export function useShowRequests(onShow: (shown: Shown) => void) {
	const latest = useLatest(onShow);
	useEffect(() => {
		function heard(event: Event) {
			if (!(event instanceof CustomEvent)) return;
			const shown = ShownSchema.safeParse(event.detail);
			if (shown.success) latest.current(shown.data);
		}
		window.addEventListener(SHOW, heard);
		return () => window.removeEventListener(SHOW, heard);
	}, [latest]);
}

// What the window holds to show until its page takes it, and how that page says it has; a new
// request each time, so the same post asked twice opens twice.
export type Showing = { shown: Shown | null; taken: () => void };

export const ShowingContext = createContext<Showing>({ shown: null, taken: () => {} });

// Opens what is to be shown on `page` with `open` (a draft's page, an idea's peek), once,
// whether the request came before the page mounted or while it was open.
export function useShowing(page: Shown["page"], open: (id: string) => void) {
	const { shown, taken } = useContext(ShowingContext);
	const latest = useLatest(open);
	useEffect(() => {
		if (shown === null || shown.page !== page) return;
		latest.current(shown.id);
		taken();
	}, [shown, page, taken, latest]);
}
