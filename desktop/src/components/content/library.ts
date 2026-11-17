import { AssetIdSchema, safe } from "@xsocial/common";
import type { Embed, Library } from "@xsocial/ui";

import { type Asset, api, assetUrl, type Purpose } from "@/api";
import { onChanged } from "@/hooks/pages";
import { toast } from "@/toasts";

// What an idea or a draft adds to the library, as it is written: the org's own, made to be
// posted. Changed in the library afterwards, for a brand's file or someone else's.
const WRITTEN: Purpose = "content";

// The org's library as an idea's editor (`MarkdownEditor`'s `library`) and a draft's files
// (the composer's `Picker`) reach it: its assets
// found by id or browsed a page at a time (every purpose, the editor's picker), a file pasted or
// dropped added, the system's picker opened. A failure shows as a toast, and the editor is told
// nothing came of it.
export const library: Library = {
	// The editor gives the id as it read it in the markdown, a plain string: branded here.
	find: async (id) => {
		const asset = await api.asset(AssetIdSchema.parse(id));
		if (asset === null) return null;
		return embedOf(asset);
	},
	add: async (file) => {
		const added = await safe(() => api.addAssetBytes({ file, purpose: WRITTEN }));
		const error = added.error();
		if (error) {
			toast(error.message);
			return null;
		}
		return embedOf(added.unwrap());
	},
	pick: async (media) => {
		const picked = await safe(() => api.pickAssets({ purpose: WRITTEN, media }));
		const error = picked.error();
		if (error) {
			toast(error.message);
			return [];
		}
		return picked.unwrap().map(embedOf);
	},
	browse: async ({ kind, search, from }) => {
		const filter = { kind, purpose: null, shipped: null, tag: null, search: wordsOf(search) };
		const page = await api.assets(filter, from);
		return { ...page, items: page.items.map(embedOf) };
	},
	// The library's assets, their names and tags: what the picker browses changes with them.
	onChange: (changed) => onChanged(changed, ["assets", "content-tags"]),
	report: toast,
};

// The words to search for; null for none, which keeps every asset.
function wordsOf(search: string): string | null {
	const words = search.trim();
	if (words === "") return null;
	return words;
}

// An asset as the editor shows it, read through the app's own address.
export function embedOf(asset: Asset): Embed {
	return {
		id: asset.id,
		kind: asset.kind,
		name: asset.name,
		mime: asset.mime,
		bytes: asset.bytes,
		alt: asset.alt,
		url: assetUrl(asset.id),
	};
}
