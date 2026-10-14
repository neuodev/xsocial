import { safe } from "@xsocial/common";

// Whether a link in one of the agent's answers is a web page, the only kind the panel opens (as
// the desktop window does), so a link can never open a local file or run a script.
//
// | link                                   | opens |
// | -------------------------------------- | ----- |
// | `https://www.linkedin.com/in/jane-doe` | yes   |
// | `http://example.com`                   | yes   |
// | `javascript:alert(1)`                  | no    |
// | `file:///etc/passwd`                   | no    |
// | `/in/jane-doe` (not a whole address)   | no    |
export function isWebPage(url: string): boolean {
	const parsed = safe(() => new URL(url));
	if (parsed.errored()) return false;
	const { protocol } = parsed.unwrap();
	return protocol === "http:" || protocol === "https:";
}
