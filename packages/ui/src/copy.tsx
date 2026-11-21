import { safe } from "@xsocial/common";
import { Check, Copy } from "lucide-react";
import { useState } from "react";

import { IconButton } from "@/button";

/** How long the check shows on a copy button once it copied, in milliseconds. */
const COPIED_FOR = 2000;

/**
 * Copies `text` in one click, to paste it elsewhere (a comment, on LinkedIn); a check for
 * `COPIED_FOR` once copied. Resting with nothing to copy. A copy the browser refuses (no
 * permission) shows no check: nothing was copied.
 *
 *   [⧉] → click → [✓] "Copied" → 2 s → [⧉]
 */
export function CopyButton({ text }: { text: string }) {
	const [copied, setCopied] = useState(false);

	/** Copies the words, then shows the check for `COPIED_FOR`. */
	async function copy() {
		const written = await safe(navigator.clipboard.writeText(text));
		if (written.errored()) return;
		setCopied(true);
		setTimeout(() => setCopied(false), COPIED_FOR);
	}

	return (
		<IconButton
			label={copied ? "Copied" : "Copy"}
			icon={<CopyIcon copied={copied} />}
			size="sm"
			disabled={text.trim() === ""}
			onClick={copy}
		/>
	);
}

/** The copy button's icon: a check once copied, else the copy mark. */
function CopyIcon({ copied }: { copied: boolean }) {
	if (copied) return <Check className="size-4" aria-hidden="true" />;
	return <Copy className="size-4" aria-hidden="true" />;
}
