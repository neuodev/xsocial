import { useState } from "react";

import { initials } from "@/format";

// A person's round picture, or their initials on a soft grey disc when there is none or it
// fails to load (LinkedIn's picture links expire after a few weeks). It is decorative: the
// name always sits beside it, so screen readers skip it. No referrer is sent, so LinkedIn's
// image host sees a plain anonymous request.
export function Avatar({ label, url }: { label: string; url: string | null }) {
	const [failed, setFailed] = useState<string | null>(null);

	if (url === null || failed === url) return <Initials label={label} />;
	return (
		<img
			src={url}
			alt=""
			referrerPolicy="no-referrer"
			onError={() => setFailed(url)}
			className="size-9 shrink-0 rounded-full border border-hairline bg-hairline-soft object-cover"
		/>
	);
}

function Initials({ label }: { label: string }) {
	return (
		<span
			aria-hidden="true"
			className="flex size-9 shrink-0 items-center justify-center rounded-full bg-hairline-soft text-label-sm text-body"
		>
			<bdi>{initials(label)}</bdi>
		</span>
	);
}
