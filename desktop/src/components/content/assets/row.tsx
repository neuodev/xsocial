import { type OverflowAction, OverflowMenu, sizeOf } from "@xsocial/ui";
import { Download, Eye, ImageIcon, Trash2 } from "lucide-react";
import { startTransition, useState } from "react";

import { type Asset, type AssetUse, api, assetUrl, type ContentTag, type Purpose } from "@/api";
import { download } from "@/components/content/refs/preview";
import { FileKindIcon } from "@/components/content/refs/row";
import { TagLabel, TagMenu } from "@/components/content/tags";
import { shortDate } from "@/format";
import { useItem } from "@/hooks/optimistic/item";

/**
 * One file of the library, Linear-style: one dense line across the panel, a click on it looking
 * at it whole (`onPreview`). Its picture (an image's own, small) or its kind's icon, its name and
 * its note in grey, its tags, what it is for, its size and the day it was added; at the end,
 * shown as the row is hovered or focused, its tag button and its "…": Preview, Download, Delete.
 *
 *   ▣  offsite.png  The 2026 offsite, for hiring   (Hiring)  Content    48 KB   Oct 22  🏷 …
 *   📄  brand-guide.pdf                                       Design system  2.4 MB  Oct 20
 *
 * Delete is greyed, saying why, for a file something holds (`inUse`): one that went out in a
 * published post, is in a post on Publora, or is a ref's file. Optimistic
 * (hooks/optimistic/item.ts): the row leaves the list at once, held out until it loads again,
 * which lists it again if refused.
 */
export function AssetRow({
	asset,
	tags,
	onPreview,
}: {
	/** The file it shows. */
	asset: Asset;
	/** The org's tags, to pick from. */
	tags: ContentTag[];
	/** Looks at the file whole. */
	onPreview: () => void;
}) {
	const item = useItem();
	/** Takes the row off the list at once, and deletes the file. */
	const remove = () => startTransition(() => item.leave(api.removeAsset(asset.id)));
	return (
		<li className="group flex h-11 items-center gap-3 px-6 text-body-md hover:bg-hairline-soft focus-within:bg-hairline-soft">
			<button
				type="button"
				onClick={onPreview}
				className="flex min-w-0 flex-1 cursor-pointer items-center gap-3 text-start focus-visible:outline-none"
			>
				<Picture asset={asset} />
				<span className="flex min-w-0 flex-1 items-baseline gap-2">
					<span dir="auto" className="max-w-[60%] shrink-0 truncate text-ink">
						{asset.name}
					</span>
					<span dir="auto" className="min-w-0 truncate text-mute">
						{asset.note}
					</span>
				</span>
				<span className="flex shrink-0 items-center gap-1.5">
					{asset.tags.map((tag) => (
						<TagLabel key={tag.id} tag={tag} />
					))}
				</span>
			</button>
			<span className="w-28 shrink-0 truncate text-body-sm text-mute">
				{NAME_BY_PURPOSE[asset.purpose]}
			</span>
			<span className="w-16 shrink-0 text-end text-body-sm text-mute tabular-nums">
				{sizeOf(asset.bytes)}
			</span>
			<span className="w-14 shrink-0 text-end text-body-sm text-faint tabular-nums">
				{shortDate(asset.createdAt)}
			</span>
			<span className="flex w-14 shrink-0 items-center justify-end gap-0.5 opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100 has-data-popup-open:opacity-100">
				<TagMenu
					has={asset.tags}
					tags={tags}
					size="sm"
					onTag={(tagIds) => api.updateAsset({ id: asset.id, change: { tagIds } })}
				/>
				<OverflowMenu
					label={`${asset.name} actions`}
					actions={actionsOf({ asset, onPreview, onDelete: remove })}
				/>
			</span>
		</li>
	);
}

/** What each purpose is called in the list. */
const NAME_BY_PURPOSE: Record<Purpose, string> = {
	content: "Content",
	"design-system": "Design system",
	reference: "Reference",
};

/**
 * Why a file something holds can't be deleted, as the API refuses it (`Use::why` in
 * packages/core/src/assets.rs).
 */
const REASON_BY_USE: Record<AssetUse, string> = {
	shipped: "It went out in a published post, so it stays in the library.",
	post: "It is in a post on Publora: take it out of the post first.",
	ref: "It is a ref's file: delete the ref instead.",
};

/**
 * The "…" menu's actions: look at it, save it to Downloads, delete it (greyed, saying why, for
 * one something holds).
 */
function actionsOf({
	asset,
	onPreview,
	onDelete,
}: {
	/** The file they act on. */
	asset: Asset;
	/** Looks at the file whole. */
	onPreview: () => void;
	/** Deletes the file. */
	onDelete: () => void;
}): OverflowAction[] {
	return [
		{ label: "Preview", icon: <Eye aria-hidden="true" />, onClick: onPreview },
		{ label: "Download", icon: <Download aria-hidden="true" />, onClick: () => download(asset.id) },
		{
			label: "Delete",
			icon: <Trash2 aria-hidden="true" />,
			danger: true,
			disabled: keptBecause(asset.inUse),
			onClick: onDelete,
		},
	];
}

/** Why it can't be deleted; none when it can. */
function keptBecause(use: AssetUse | null): string | undefined {
	if (use === null) return undefined;
	return REASON_BY_USE[use];
}

/**
 * An image's own picture, as small as the other kinds' icons, cropped square, described by its
 * alt text (its name until one is written); a video's or any other file's icon, and the image
 * icon for a picture that can't be shown.
 */
function Picture({ asset }: { asset: Asset }) {
	const [broken, setBroken] = useState(false);
	if (asset.kind !== "image")
		return <FileKindIcon mime={asset.mime} className="size-4 shrink-0 text-mute" />;
	if (broken) return <ImageIcon aria-hidden="true" className="size-4 shrink-0 text-mute" />;
	return (
		<img
			src={assetUrl(asset.id)}
			alt={altOf(asset)}
			onError={() => setBroken(true)}
			className="size-5 shrink-0 rounded-sm border border-hairline object-cover"
		/>
	);
}

/** What an image shows, for those who can't see it: its alt text, else its name. */
export function altOf(asset: Asset): string {
	if (asset.alt === null) return asset.name;
	return asset.alt;
}
