import "@xsocial/ui/styles.css";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "@/panel/app";

// The panel follows the computer's light or dark mode: the theme picked in the desktop app's
// Settings lives in that app's window, out of the extension's reach. `data-theme` switches
// the design tokens (desktop/src/styles.css).
const dark = window.matchMedia("(prefers-color-scheme: dark)");
function applyTheme() {
	document.documentElement.dataset.theme = dark.matches ? "dark" : "light";
}
applyTheme();
dark.addEventListener("change", applyTheme);

const root = document.getElementById("root");
if (!root) throw new Error("panel.html must contain a #root element");

createRoot(root).render(
	<StrictMode>
		<App />
	</StrictMode>,
);
