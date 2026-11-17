import { safe } from "@xsocial/common";
import { Check, Copy } from "lucide-react";
import { useState } from "react";

import { IconButton } from "@/button";
import { toast } from "@/toasts";

/** How long "Copied" shows on a copy button after it was pressed, in milliseconds. */
const COPIED_FOR = 2000;

/**
 * Copies `text`, a comment to paste on LinkedIn; a check for a moment once it is copied. Resting
 * with nothing to copy. The composer's comment has one, and each of Xsocial's choices.
 */
export function CopyButton({ text }: { text: string }) {
	const [copied, setCopied] = useState(false);

	/** Copies the words, then shows the check for `COPIED_FOR`; a copy the system refused toasts. */
	async function copy() {
		const written = await safe(navigator.clipboard.writeText(text));
		if (written.errored()) {
			toast(`Couldn't copy: ${written.error().message}`);
			return;
		}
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
