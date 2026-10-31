import "@xsocial/ui/styles.css";

import { startDrops } from "@xsocial/ui";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "@/app";
import { startCodeSize } from "@/code";
import { startSize } from "@/size";
import { startTheme } from "@/theme";

// What the window does before the app draws: follow the system's light or dark, keep its text
// and code sizes, and never let a file dropped where nothing takes it replace the app.
startTheme();
startSize();
startCodeSize();
startDrops();

// The app, drawn into index.html's one element.
const root = document.getElementById("root");
if (!root) throw new Error("index.html must contain a #root element");

createRoot(root).render(
	<StrictMode>
		<App />
	</StrictMode>,
);
