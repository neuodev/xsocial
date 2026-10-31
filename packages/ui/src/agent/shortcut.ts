// The window's shortcuts, Linear's: a letter with ⌘ on a Mac, with Ctrl elsewhere. ⌘J opens the
// agent from anywhere and closes it again; ⌘K, the spotlight; ⌘B, the sidebar, collapsed or not;
// ⌘N, in the agent, a new chat. Pure, so they are tested without a keyboard: the platform is
// passed in.

// Whether the computer is a Mac, by its browser's user agent: macOS's WebKit (the desktop window)
// and Chrome on a Mac both say "Macintosh".
export function isMac(userAgent: string): boolean {
	return userAgent.includes("Macintosh") || userAgent.includes("Mac OS X");
}

// A shortcut's keys, as a tooltip or a keycap shows them, one keycap each.
//   a Mac → ["⌘", "J"]; elsewhere → ["Ctrl", "J"]; a Mac, "k" → ["⌘", "K"]
export function keysOf(mac: boolean, letter = "j"): string[] {
	return [mac ? "⌘" : "Ctrl", letter.toUpperCase()];
}

// Whether a key pressed is the shortcut of `letter` (J by default): the letter with ⌘ on a Mac,
// with Ctrl elsewhere, and no other modifier, so ⌘⇧J (Chrome's downloads on a Mac) and the like
// stay the browser's.
//
// | mac | pressed     | letter | shortcut |
// | --- | ----------- | ------ | -------- |
// | yes | ⌘J          | j      | yes      |
// | yes | Ctrl+J      | j      | no       |
// | yes | ⌘⇧J         | j      | no       |
// | no  | Ctrl+J      | j      | yes      |
// | no  | J           | j      | no       |
// | yes | ⌘K          | k      | yes      |
// | yes | ⌘K          | j      | no       |
// | yes | ⌘N          | n      | yes      |
export function isShortcut(
	key: Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "altKey" | "shiftKey">,
	mac: boolean,
	letter = "j",
): boolean {
	if (key.key.toLowerCase() !== letter || key.altKey || key.shiftKey) return false;
	if (mac) return key.metaKey && !key.ctrlKey;
	return key.ctrlKey && !key.metaKey;
}
