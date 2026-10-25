// The shortcut that opens the agent from anywhere, and closes it again: ⌘J on a Mac, Ctrl+J
// elsewhere, as Linear's. Pure, so it is tested without a keyboard: the platform is passed in.

// Whether the computer is a Mac, by its browser's user agent: macOS's WebKit (the desktop window)
// and Chrome on a Mac both say "Macintosh".
export function isMac(userAgent: string): boolean {
	return userAgent.includes("Macintosh") || userAgent.includes("Mac OS X");
}

// The shortcut's keys, as its tooltip shows them, one keycap each.
//   a Mac → ["⌘", "J"]; elsewhere → ["Ctrl", "J"]
export function keysOf(mac: boolean): string[] {
	return [mac ? "⌘" : "Ctrl", "J"];
}

// Whether a key pressed is the shortcut: J with ⌘ on a Mac, with Ctrl elsewhere, and no other
// modifier, so ⌘⇧J (Chrome's downloads on a Mac) and the like stay the browser's.
//
// | mac | pressed     | shortcut |
// | --- | ----------- | -------- |
// | yes | ⌘J          | yes      |
// | yes | Ctrl+J      | no       |
// | yes | ⌘⇧J         | no       |
// | no  | Ctrl+J      | yes      |
// | no  | J           | no       |
export function isShortcut(
	key: Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "altKey" | "shiftKey">,
	mac: boolean,
): boolean {
	if (key.key.toLowerCase() !== "j" || key.altKey || key.shiftKey) return false;
	if (mac) return key.metaKey && !key.ctrlKey;
	return key.ctrlKey && !key.metaKey;
}
