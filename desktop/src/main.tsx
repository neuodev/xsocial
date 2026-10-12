import "@xsocial/ui/styles.css";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "@/app";
import { startSize } from "@/size";
import { startTheme } from "@/theme";

startTheme();
startSize();

const root = document.getElementById("root");
if (!root) throw new Error("index.html must contain a #root element");

createRoot(root).render(
	<StrictMode>
		<App />
	</StrictMode>,
);
