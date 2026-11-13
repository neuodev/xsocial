import type { AssetId } from "@xsocial/common";
import { type Embed, IconButton, Picker, Skeleton } from "@xsocial/ui";
import { Paperclip, X } from "lucide-react";
import { useRef, useState } from "react";

import { type Asset, api, assetUrl, type Medium } from "@/api";
import type { Draft } from "@/components/content/drafts/saving";
import { library } from "@/components/content/library";
import { FileKindIcon } from "@/components/content/refs/row";
import { fileSize } from "@/format";
import { useCommand } from "@/hooks/command";

// The files a draft carries (images, a video, a PDF), Linear's attachments: one compact row
// each, then "Add files", which opens the org's library under it to pick from, or to upload
// from the computer into it. A draft not made yet holds them waiting, by their library id, and
// they go in as it is made; a saved one shows Publora's, each "Processing…" until it is ready.
// Remove (×) shows as a row is hovered.
//
//   [▣]  team.png   Image                                             [×]
//   [▤]  deck.pdf   PDF · Processing…
//   📎 Add files
export function Files({ draft }: { draft: Draft }) {
	return (
		<section aria-label="Files" className="flex flex-col gap-1.5">
			<SavedFiles draft={draft} />
			{draft.waiting.map((assetId) => (
				<WaitingFile
					key={assetId}
					assetId={assetId}
					onRemove={() => draft.removeWaiting(assetId)}
				/>
			))}
			<AddFiles onPick={draft.addFiles} />
		</section>
	);
}

// The files in a saved draft, as Publora has them; none before it is made.
function SavedFiles({ draft }: { draft: Draft }) {
	if (draft.saved === null) return null;
	return (
		<>
			{draft.saved.media.map((medium) => (
				<MediumFile
					key={medium.id}
					medium={medium}
					onRemove={() => draft.removeMedium(medium.id)}
				/>
			))}
		</>
	);
}

// A file in Publora: its name and kind, and "Processing…" until Publora has it ready.
function MediumFile({ medium, onRemove }: { medium: Medium; onRemove: () => void }) {
	return (
		<FileRow
			name={nameOf(medium)}
			meta={mediumMeta(medium)}
			mime={mimeOf(medium)}
			picture={pictureOf(medium)}
			onRemove={onRemove}
		/>
	);
}

// A medium's name: its file's, else "A file" (one put in on Publora's app may have none).
function nameOf(medium: Medium): string {
	if (medium.name === null) return "A file";
	return medium.name;
}

function mimeOf(medium: Medium): string {
	if (medium.mime === null) return "";
	return medium.mime;
}

// The library's picture of an image medium; none for another kind, or one not from the library.
function pictureOf(medium: Medium): string | null {
	if (medium.kind !== "image" || medium.assetId === null) return null;
	return assetUrl(medium.assetId);
}

// What a medium is, and whether Publora is still processing it.
//
// | kind     | ready | meta                  |
// | -------- | ----- | --------------------- |
// | image    | yes   | "Image"               |
// | document | no    | "PDF · Processing…"   |
export function mediumMeta(medium: Medium): string {
	const kind = kindName(medium.kind);
	if (medium.ready) return kind;
	return `${kind} · Processing…`;
}

function kindName(kind: Medium["kind"]): string {
	if (kind === "image") return "Image";
	if (kind === "video") return "Video";
	if (kind === "document") return "PDF";
	return "File";
}

// A file of the library waiting to go in, read from it; a row of its shape while it loads, and
// what it was once it is gone from the library.
function WaitingFile({ assetId, onRemove }: { assetId: AssetId; onRemove: () => void }) {
	const [asset] = useCommand(() => api.asset(assetId), assetId);
	if (asset.state === "loading") return <RowSkeleton />;
	if (asset.state === "failed" || asset.data === null) {
		return (
			<FileRow
				name="A file"
				meta="Gone from the library"
				mime=""
				picture={null}
				onRemove={onRemove}
			/>
		);
	}
	return <AssetFile asset={asset.data} onRemove={onRemove} />;
}

function AssetFile({ asset, onRemove }: { asset: Asset; onRemove: () => void }) {
	return (
		<FileRow
			name={asset.name}
			meta={fileSize(asset.bytes)}
			mime={asset.mime}
			picture={assetPicture(asset)}
			onRemove={onRemove}
		/>
	);
}

function assetPicture(asset: Asset): string | null {
	if (asset.kind !== "image") return null;
	return assetUrl(asset.id);
}

// One file, one compact row: its picture (an image's own, small) or its kind's icon in a tile,
// its name, what it is in faint, and × as it is hovered.
function FileRow({
	name,
	meta,
	mime,
	picture,
	onRemove,
}: {
	name: string;
	meta: string;
	mime: string;
	picture: string | null;
	onRemove: () => void;
}) {
	return (
		<div className="group flex h-11 items-center gap-3 rounded-md border border-hairline ps-1.5 pe-1 transition-colors hover:bg-hairline-soft">
			<Tile name={name} mime={mime} picture={picture} />
			<span className="flex min-w-0 flex-1 items-baseline gap-2">
				<span dir="auto" className="truncate text-body-md text-ink">
					{name}
				</span>
				<span className="shrink-0 text-body-sm text-faint">{meta}</span>
			</span>
			<span className="shrink-0 opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
				<IconButton
					size="sm"
					label={`Remove ${name}`}
					icon={<X aria-hidden="true" className="size-3.5" />}
					onClick={onRemove}
				/>
			</span>
		</div>
	);
}

// An image's own picture, cropped square; else its kind's icon, in a tile of the same size.
function Tile({ name, mime, picture }: { name: string; mime: string; picture: string | null }) {
	const [broken, setBroken] = useState(false);
	if (picture === null || broken) {
		return (
			<span className="flex size-8 shrink-0 items-center justify-center rounded-sm border border-hairline bg-canvas">
				<FileKindIcon mime={mime} className="size-4 text-mute" />
			</span>
		);
	}
	return (
		<img
			src={picture}
			alt={name}
			onError={() => setBroken(true)}
			className="size-8 shrink-0 rounded-sm border border-hairline object-cover"
		/>
	);
}

// "Add files": opens the library's picker under it, whose picks go in the draft.
function AddFiles({ onPick }: { onPick: (embeds: Embed[]) => void }) {
	const button = useRef<HTMLButtonElement>(null);
	const [open, setOpen] = useState(false);
	return (
		<>
			<button
				ref={button}
				type="button"
				onClick={() => setOpen(true)}
				className="flex h-8 w-fit cursor-pointer items-center gap-2 rounded-sm px-2 text-body-md text-mute transition-colors hover:bg-hairline-soft hover:text-ink"
			>
				<Paperclip aria-hidden="true" className="size-4" />
				Add files
			</button>
			<Picking
				open={open}
				anchor={button.current}
				onPick={(embeds) => {
					setOpen(false);
					onPick(embeds);
				}}
				onClose={() => setOpen(false)}
			/>
		</>
	);
}

// The library's picker, while open, under the button that opened it.
function Picking({
	open,
	anchor,
	onPick,
	onClose,
}: {
	open: boolean;
	anchor: HTMLElement | null;
	onPick: (embeds: Embed[]) => void;
	onClose: () => void;
}) {
	if (!open || anchor === null) return null;
	return (
		<Picker
			library={library}
			kind={null}
			anchor={() => anchor.getBoundingClientRect()}
			onPick={onPick}
			onClose={onClose}
		/>
	);
}

function RowSkeleton() {
	return (
		<div className="flex h-11 items-center gap-3 rounded-md border border-hairline ps-1.5">
			<span className="sr-only">Loading the file</span>
			<Skeleton className="size-8" />
			<Skeleton className="h-4 w-40" />
		</div>
	);
}
