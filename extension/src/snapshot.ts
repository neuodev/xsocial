import { safeAsync } from "@xsocial/common";

// The page's full HTML as it is now: `document.documentElement.outerHTML`, after LinkedIn's
// scripts have rendered it, so it holds what you see (not the near-empty shell the server
// first sends).
//
// The one-line function runs through chrome.scripting in the extension's isolated world: it
// shares the page's DOM but not its JavaScript, so LinkedIn's scripts cannot see it run, and
// it only reads, so the DOM is left as it was.
//
// Null when Chrome keeps extensions out of the tab (chrome:// pages), or it has closed; its
// callers only read LinkedIn pages.
//
//   await snapshot(42)
//   → { url: "https://www.linkedin.com/in/jane/", title: "Jane Doe | LinkedIn",
//       html: "<html lang=\"en\">…</html>", takenAt: 1791000000000 }
export async function snapshot(tabId: number) {
	const injected = await safeAsync(() =>
		chrome.scripting.executeScript({
			target: { tabId },
			func: () => ({
				url: window.location.href,
				title: document.title,
				html: document.documentElement.outerHTML,
				takenAt: Date.now(),
			}),
		}),
	);
	if (injected.errored()) return null;
	const page = injected.unwrap().at(0)?.result;
	if (!page) return null;
	return page;
}
