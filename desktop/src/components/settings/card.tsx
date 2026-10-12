import type { ReactNode } from "react";

import { matches, useSearch } from "@/components/settings/search";

// A settings section: a hairline card with a label and a line of help under it. While the user
// searches the settings (search.tsx), it shows only if what they typed is in its title, its help
// or its `keywords`: the names of the settings inside it that neither says, e.g. "Repost on its
// own" in Publishing.
export function Card({
	title,
	help,
	keywords = [],
	children,
}: {
	title: string;
	help: string;
	keywords?: string[];
	children: ReactNode;
}) {
	const query = useSearch();
	if (!matches(query, [title, help, ...keywords])) return null;
	return (
		<section className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-5">
			<div>
				<h2 className="text-label-sm text-ink">{title}</h2>
				<p className="mt-1 text-body-sm text-mute">{help}</p>
			</div>
			{children}
		</section>
	);
}
