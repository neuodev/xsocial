import { useState } from "react";

import { initials } from "@/initials";

// `lg` for the one person a screen is about, such as the profile in the extension's panel
// (48px); `md` beside a name that heads a row or card (36px); `sm` beside a name inside one,
// such as the author of the post a comment was made on (24px), with smaller initials to match.
const SIZES = {
	lg: "size-12 text-label-sm",
	md: "size-9 text-label-sm",
	sm: "size-6 text-eyebrow",
};

type Props = { label: string; url: string | null; size: keyof typeof SIZES };

// A person's round picture, or their initials on a soft grey disc when there is none or it
// fails to load (LinkedIn's picture links expire after a few weeks). It is decorative: the
// name always sits beside it, so screen readers skip it. No referrer is sent, so LinkedIn's
// image host sees a plain anonymous request.
export function Avatar({ label, url, size }: Props) {
	const [failed, setFailed] = useState<string | null>(null);

	if (url === null || failed === url) return <Initials label={label} size={size} />;
	return (
		<img
			src={url}
			alt=""
			referrerPolicy="no-referrer"
			onError={() => setFailed(url)}
			className={`${SIZES[size]} shrink-0 rounded-full border border-hairline bg-hairline-soft object-cover`}
		/>
	);
}

function Initials({ label, size }: Omit<Props, "url">) {
	return (
		<span
			aria-hidden="true"
			className={`${SIZES[size]} flex shrink-0 items-center justify-center rounded-full bg-hairline-soft text-body`}
		>
			<bdi>{initials(label)}</bdi>
		</span>
	);
}
