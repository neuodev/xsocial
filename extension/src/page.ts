import { safeAsync } from "@xsocial/common";
import { z } from "zod";

// The page in a tab, as the Xsocial agent gets it when a message mentions "@page": the app keeps
// it and gives the agent tools to read and search it a little at a time
// (desktop/src-tauri/src/page.rs, whose `Page` this mirrors).
export const PageSchema = z.strictObject({
	url: z.string(),
	title: z.string(),
	// All of it, as rendered.
	html: z.string(),
	// What it shows, as Chrome lays it out, one line per block.
	text: z.string(),
	// Every link on it, its address made absolute by Chrome.
	links: z.array(z.strictObject({ text: z.string(), href: z.string() })),
});
export type Page = z.infer<typeof PageSchema>;

// Reads the page in tab `tabId` as it is now, on any site, through chrome.scripting in the
// extension's isolated world, as snapshot.ts does: it shares the page's DOM but not its
// JavaScript, and only reads. Fails, saying why, for a page Chrome keeps extensions out of
// (chrome:// pages, the Chrome Web Store, another extension's) or a tab that closed.
//
//   await capture(42)
//   → { url: "https://www.linkedin.com/in/jane-doe/", title: "Jane Doe | LinkedIn",
//       html: "<html lang=\"en\">…</html>", text: "Jane Doe\nFounder at Acme\n…",
//       links: [{ text: "Acme", href: "https://www.linkedin.com/company/acme/" }, …] }
export async function capture(tabId: number): Promise<Page> {
	const injected = await safeAsync(() =>
		chrome.scripting.executeScript({ target: { tabId }, func: read }),
	);
	const error = injected.error();
	if (error) throw new Error(`Xsocial cannot read this page: ${error.message}`);
	const parsed = PageSchema.safeParse(injected.unwrap().at(0)?.result);
	if (!parsed.success) throw new Error("Xsocial could not read this page");
	return parsed.data;
}

// Runs in the page, so it uses nothing from this module. `innerText` is the text as laid out,
// without what is hidden or what scripts and styles hold; a document without a body (an XML
// file) has none.
function read() {
	const body = document.body;
	return {
		url: window.location.href,
		title: document.title,
		html: document.documentElement.outerHTML,
		text: body === null ? "" : body.innerText,
		links: Array.from(document.links, (link) => ({ text: link.innerText, href: link.href })),
	};
}
