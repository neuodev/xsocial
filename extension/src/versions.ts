import type { Versions } from "@/desktop";

// What the panel tells the user when this extension is not the version the app works with, and
// how to fix it. The app ships its own copy of the extension, so updating means downloading
// that copy again; unless this extension is the newer one, when the app needs updating.
//
// | bundled | installed | says                                                        |
// | ------- | --------- | ----------------------------------------------------------- |
// | 0.3.0   | 0.2.0     | an update: download it from the app, then reload             |
// | 0.2.0   | 0.3.0     | the app is older: update the app                             |
// | null    | 0.2.0     | this app has no extension in it: update the app              |
//
// Versions compare part by part as numbers, as Chrome compares them: 0.10.0 is newer than 0.9.0.
export function updateAdvice({ bundled, installed }: Versions): string {
	if (bundled === null || (installed !== null && isNewer(installed, bundled))) {
		return "This extension is newer than your Xsocial app. Update the Xsocial app, then download the extension from it again.";
	}
	return `This is version ${installed}; your Xsocial app works with version ${bundled}. In the app, open Settings and click Download extension, then press reload on Xsocial in chrome://extensions.`;
}

// Whether version `a` is newer than `b`, both dotted numbers as in Chrome's manifests:
//
//   isNewer("0.10.0", "0.9.0") → true   (10 > 9, not "1" < "9")
//   isNewer("1.0", "1.0.0")    → false  (a missing part counts as 0)
//   isNewer("1.2.0", "1.3.0")  → false
export function isNewer(a: string, b: string): boolean {
	const left = a.split(".").map(Number);
	const right = b.split(".").map(Number);
	const length = Math.max(left.length, right.length);
	const difference = Array.from(
		{ length },
		(_, index) => (left.at(index) ?? 0) - (right.at(index) ?? 0),
	).find((part) => part !== 0);
	return difference !== undefined && difference > 0;
}
