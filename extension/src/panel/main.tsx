import "@xsocial/ui/styles.css";

import { PanelHostContext } from "@xsocial/panel";
import { startDrops } from "@xsocial/ui";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "@/panel/app";
import { EXTENSION_HOST } from "@/panel/host";

// The panel follows the computer's light or dark mode: the theme picked in the desktop app's
// Settings lives in that app's window, out of the extension's reach. `data-theme` switches
// the design tokens (desktop/src/styles.css).
const dark = window.matchMedia("(prefers-color-scheme: dark)");
function applyTheme() {
	document.documentElement.dataset.theme = dark.matches ? "dark" : "light";
}
applyTheme();
dark.addEventListener("change", applyTheme);

// A file dropped where nothing takes it (anywhere but the agent's box) is refused, rather than
// opening in the panel in its place.
startDrops();

// The panel, drawn into panel.html's one element, its shared views (@xsocial/panel) asking the
// app through the extension's host (host.ts).
const root = document.getElementById("root");
if (!root) throw new Error("panel.html must contain a #root element");

createRoot(root).render(
	<StrictMode>
		<PanelHostContext.Provider value={EXTENSION_HOST}>
			<App />
		</PanelHostContext.Provider>
	</StrictMode>,
);
