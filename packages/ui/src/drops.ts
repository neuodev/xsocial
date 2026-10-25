// What a drag over the window needs of its event: whether a drop zone under it took it already,
// and how to refuse it. A `DragEvent`'s, as the browser sends it.
type Drag = {
	defaultPrevented: boolean;
	preventDefault: () => void;
	dataTransfer: { dropEffect: DataTransfer["dropEffect"] } | null;
};

// A file dropped where nothing takes it opens in place of the app: the webview's (or the side
// panel's) default for a drop no page handles, which leaves the user before an image with no way
// back but reloading. So a drag the app doesn't take is refused everywhere, from the window,
// which hears it last: the cursor says it can't be dropped there, and it never is. A drop zone
// under it (an idea's editor, Refs, the agent's box) takes it first, and keeps it. Started once,
// by the desktop window and by the extension's panel, before they draw.
export function startDrops() {
	window.addEventListener("dragover", refuseStray);
	window.addEventListener("drop", refuseStray);
}

// Refuses a drag no drop zone took (one that did called `preventDefault` before it got here):
// cancelled, so the webview doesn't open the file, and shown as droppable nowhere ("none").
export function refuseStray(drag: Drag) {
	if (drag.defaultPrevented) return;
	drag.preventDefault();
	if (drag.dataTransfer) drag.dataTransfer.dropEffect = "none";
}
