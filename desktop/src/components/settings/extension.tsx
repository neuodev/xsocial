import { safe } from "@xsocial/common";
import { Button, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { api, type ExtensionVersions } from "@/api";
import { Snippet } from "@/components/common/snippet";
import { Unavailable } from "@/components/common/unavailable";
import { Block } from "@/components/settings/card";
import { type Loaded, useCommand } from "@/hooks/command";
import { toast } from "@/toasts";

// Installing the Chrome extension, whose side panel shows whether the LinkedIn profile open in
// Chrome is a lead. Chrome only lets other programs install extensions from its store, so the
// app saves its bundled copy to Downloads and guides the user through "Load unpacked"; a later
// download replaces those files, and Chrome's reload button picks them up. A block of the App
// page's Connections group (settings.tsx).
//
//   Chrome extension
//   Shows, beside any LinkedIn profile you open in Chrome, whether they are one of your leads, …
//   Version 0.2.0, up to date in Chrome.
//   (Download extension)
export function ChromeExtension() {
	const [versions] = useCommand(api.extensionVersions, "", { topics: ["settings"] });
	const [folder, setFolder] = useState<string | null>(null);

	async function download() {
		const saved = await safe(api.downloadExtension);
		if (saved.errored()) return toast(saved.error().message);
		setFolder(saved.unwrap());
	}

	return (
		<Block
			label="Chrome extension"
			help="Shows, beside any LinkedIn profile you open in Chrome, whether they are one of your leads, and adds them in a click."
		>
			<Installed versions={versions} />
			<Button variant="primary" onClick={download} className="self-start">
				Download extension
			</Button>
			<Steps folder={folder} />
		</Block>
	);
}

// Which version Chrome runs against the one this app works with.
function Installed({ versions }: { versions: Loaded<ExtensionVersions> }) {
	if (versions.state === "loading") return <Skeleton className="h-5 w-64" />;
	if (versions.state === "failed") return <Unavailable what="the extension's version" />;
	return <p className="text-body-sm text-body">{versionLine(versions.data)}</p>;
}

// What the card says about the versions:
//
// | bundled | installed | says                                                               |
// | ------- | --------- | ------------------------------------------------------------------ |
// | null    | any       | This build of Xsocial has no extension in it.                      |
// | 0.2.0   | null      | Version 0.2.0. Not seen in Chrome since Xsocial started.           |
// | 0.2.0   | 0.2.0     | Version 0.2.0, up to date in Chrome.                               |
// | 0.2.0   | 0.1.0     | Chrome runs version 0.1.0; this app needs 0.2.0. Download it again… |
function versionLine({ bundled, installed, current }: ExtensionVersions): string {
	if (bundled === null) return "This build of Xsocial has no extension in it.";
	if (installed === null) return `Version ${bundled}. Not seen in Chrome since Xsocial started.`;
	if (current) return `Version ${bundled}, up to date in Chrome.`;
	return `Chrome runs version ${installed}; this app needs ${bundled}. Download it again, then press reload on the extension's card in chrome://extensions.`;
}

// After a download: where the folder is and the three steps in Chrome. The first time only;
// an extension already loaded from that folder just needs reloading.
function Steps({ folder }: { folder: string | null }) {
	if (folder === null) return null;
	return (
		<div className="flex flex-col gap-3 border-t border-hairline pt-3">
			<p className="text-body-sm text-body">
				Saved to <span className="font-mono text-ink">{folder}</span>, now shown in Finder. In
				Chrome:
			</p>
			<ol className="flex list-decimal flex-col gap-1 ps-5 text-body-sm text-body">
				<li>Open the address below.</li>
				<li>Turn on Developer mode, at the top right.</li>
				<li>Click Load unpacked and choose the Xsocial Extension folder.</li>
			</ol>
			<Snippet label="Chrome's extensions page" text="chrome://extensions" />
			<p className="text-body-sm text-mute">
				Already installed? Press reload on its card instead; Chrome reads the new files.
			</p>
		</div>
	);
}
