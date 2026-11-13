import { Button } from "@xsocial/ui";
import { useState } from "react";

import { toastFailure } from "@/api";

// A block of text with a button that copies it: a config entry, a command to run.
export function Snippet({ label, text }: { label: string; text: string }) {
	const [done, setDone] = useState(false);

	async function copy() {
		const copied = await toastFailure(navigator.clipboard.writeText(text));
		if (copied) setDone(true);
		setTimeout(() => setDone(false), 2000);
	}

	const action = done ? "Copied" : "Copy";
	return (
		<div className="flex flex-col gap-2">
			<p className="text-body-sm text-body">{label}</p>
			<div className="flex items-start gap-3">
				<pre className="flex-1 overflow-x-auto whitespace-pre-wrap break-all rounded-sm bg-hairline-soft px-3 py-2 font-mono text-body-sm text-ink">
					{text}
				</pre>
				<Button variant="ghost" onClick={copy}>
					{action}
				</Button>
			</div>
		</div>
	);
}
