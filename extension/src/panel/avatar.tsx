import { useState } from "react";

// The first letter of the first and last words: "Jane van Doe" → "JD", "Jane" → "J". The same
// rule as the desktop window's avatars (desktop/src/format.ts).
function initials(label: string): string {
	const words = label.split(/[\s-]+/).filter((word) => word !== "");
	const ends = words.filter((_, index) => index === 0 || index === words.length - 1);
	return ends
		.map((word) => Array.from(word).at(0))
		.join("")
		.toUpperCase();
}

// A person's round picture, 48px, or their initials on a soft grey disc when there is none or
// it fails to load (LinkedIn's picture links expire after a few weeks). Decorative: the name
// always sits beside it. No referrer is sent, so LinkedIn's image host sees a plain request.
export function Avatar({ label, url }: { label: string; url: string | null }) {
	const [failed, setFailed] = useState<string | null>(null);

	if (url === null || failed === url) return <Initials label={label} />;
	return (
		<img
			src={url}
			alt=""
			referrerPolicy="no-referrer"
			onError={() => setFailed(url)}
			className="size-12 shrink-0 rounded-full border border-hairline bg-hairline-soft object-cover"
		/>
	);
}

function Initials({ label }: { label: string }) {
	return (
		<span
			aria-hidden="true"
			className="flex size-12 shrink-0 items-center justify-center rounded-full bg-hairline-soft text-label-sm text-body"
		>
			<bdi>{initials(label)}</bdi>
		</span>
	);
}
