import type { AssetId } from "@xsocial/common";
import { Button, type Embed, IconButton, Picker, ProgressBar, Skeleton } from "@xsocial/ui";
import { cva } from "class-variance-authority";
import { Paperclip, RotateCcw, X } from "lucide-react";
import { type ReactNode, useState } from "react";

import { type Asset, api, assetUrl, type Medium, toastFailure } from "@/api";
import { altOf } from "@/components/content/assets/row";
import type { Draft } from "@/components/content/drafts/saving";
import { barOf, failureWords, metaOf, type UploadRow } from "@/components/content/drafts/uploading";
import { library } from "@/components/content/library";
import { FileViewer } from "@/components/content/refs/preview";
import { FileKindIcon } from "@/components/content/refs/row";
import { useCommand } from "@/hooks/command";
import type { Uploading } from "@/hooks/optimistic/uploads";

/**
 * The files a draft carries, Linear's attachments: one row each, then "Add files", which picks
 * from the library or uploads into it. A draft not made yet holds them waiting; a saved one shows
 * Publora's. A file on its way shows at once, its progress on a bar at its foot. A file in the
 * library opens with a click. Remove (×) shows on hover.
 *
 *   [▣]  team.png                                            [×]
 *        Image
 *   [▶]  teaser.mp4
 *        Processing
 *   [▶]  launch.mp4
 *        Uploading
 *        ━━━━━━━━━━━━━━━━━━━━━━━━━──────────────────────
 *   (📎 Add files)
 */
export function Files({ draft, uploading }: { draft: Draft; uploading: Uploading }) {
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
			{uploading.rows.map((row) => (
				<UploadFile key={row.id} row={row} uploading={uploading} />
			))}
			<AddFiles
				onPick={(embeds) => toastFailure(draft.addFiles(embeds))}
				onChoose={uploading.choose}
			/>
		</section>
	);
}

/** The files in a saved draft, as Publora has them; none before it is made. */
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

/** A file in Publora. */
function MediumFile({ medium, onRemove }: { medium: Medium; onRemove: () => void }) {
	return (
		<FileRow
			name={nameOf(medium)}
			meta={mediumMeta(medium)}
			mime={mimeOf(medium)}
			picture={pictureOf(medium)}
			assetId={medium.assetId}
			action={<RemoveButton name={nameOf(medium)} onRemove={onRemove} />}
		/>
	);
}

/** A medium's name: its file's, else "A file" (one put in on Publora's app may have none). */
function nameOf(medium: Medium): string {
	if (medium.name === null) return "A file";
	return medium.name;
}

function mimeOf(medium: Medium): string {
	if (medium.mime === null) return "";
	return medium.mime;
}

/** The library's picture of an image medium; none for another kind, or one not from the library. */
function pictureOf(medium: Medium): string | null {
	if (medium.kind !== "image" || medium.assetId === null) return null;
	return assetUrl(medium.assetId);
}

/** A medium's kind ("Video"), or "Processing" while Publora prepares it. */
function mediumMeta(medium: Medium): string {
	if (!medium.ready) return "Processing";
	return kindName(medium.kind);
}

function kindName(kind: Medium["kind"]): string {
	if (kind === "image") return "Image";
	if (kind === "video") return "Video";
	if (kind === "document") return "PDF";
	return "File";
}

/**
 * A file of the library waiting to go in, read from it; a row of its shape while it loads, and
 * what it was once it is gone from the library.
 */
function WaitingFile({ assetId, onRemove }: { assetId: AssetId; onRemove: () => void }) {
	const [asset] = useCommand(() => api.asset(assetId), assetId, { topics: ["assets"] });
	if (asset.state === "loading") return <RowSkeleton />;
	if (asset.state === "failed" || asset.data === null) {
		return (
			<FileRow
				name="A file"
				meta="Gone from the library"
				mime=""
				picture={null}
				action={<RemoveButton name="the file" onRemove={onRemove} />}
			/>
		);
	}
	return <AssetFile asset={asset.data} onRemove={onRemove} />;
}

/** A library file waiting for the draft to be made. */
function AssetFile({ asset, onRemove }: { asset: Asset; onRemove: () => void }) {
	return (
		<FileRow
			name={asset.name}
			meta="Goes in once the draft is saved"
			mime={asset.mime}
			picture={assetPicture(asset)}
			assetId={asset.id}
			action={<RemoveButton name={asset.name} onRemove={onRemove} />}
		/>
	);
}

function assetPicture(asset: Asset): string | null {
	if (asset.kind !== "image") return null;
	return assetUrl(asset.id);
}

/** A file on its way: its step, its bar, × to stop it; failed, why and what to do. */
function UploadFile({ row, uploading }: { row: UploadRow; uploading: Uploading }) {
	return (
		<FileRow
			name={row.name}
			meta={metaOf(row)}
			mime={row.mime}
			picture={null}
			action={<StopButton row={row} uploading={uploading} />}
			failed={row.stage.kind === "failed"}
		>
			<UploadBar row={row} />
			<WhyFailed row={row} uploading={uploading} />
		</FileRow>
	);
}

/**
 * How much of the file has gone, or a sweep while the library and the post take it. Shown after
 * 300 ms only (`appear-late`), so a quick upload never flashes it.
 */
function UploadBar({ row }: { row: UploadRow }) {
	const share = barOf(row);
	if (share === undefined) return null;
	return (
		<ProgressBar
			share={share}
			label={`Uploading ${row.name}`}
			className="absolute inset-x-0 bottom-0 appear-late"
		/>
	);
}

/** None once the library has it. */
function StopButton({ row, uploading }: { row: UploadRow; uploading: Uploading }) {
	if (row.stage.kind === "attaching" || row.stage.kind === "failed") return null;
	return (
		<IconButton
			size="sm"
			label={`Stop uploading ${row.name}`}
			icon={<X aria-hidden="true" className="size-3.5" />}
			onClick={() => uploading.remove(row.id)}
		/>
	);
}

function WhyFailed({ row, uploading }: { row: UploadRow; uploading: Uploading }) {
	if (row.stage.kind !== "failed") return null;
	const words = failureWords(row, row.stage.failure);
	return (
		<div className="flex flex-col gap-2 ps-11 pt-1.5 pb-1">
			<p role="status" className="text-body-sm text-fg-secondary">
				{words.why}
			</p>
			<span className="flex items-center gap-1.5">
				<RetryButton retry={words.retry} onRetry={() => uploading.retry(row.id)} />
				<Button variant="ghost" onClick={() => uploading.remove(row.id)}>
					Remove
				</Button>
			</span>
		</div>
	);
}

function RetryButton({ retry, onRetry }: { retry: boolean; onRetry: () => void }) {
	if (!retry) return null;
	return (
		<Button variant="ghost" icon={<RotateCcw aria-hidden="true" />} onClick={onRetry}>
			Retry
		</Button>
	);
}

/** × to take a file off the draft, as its row is hovered. */
function RemoveButton({ name, onRemove }: { name: string; onRemove: () => void }) {
	return (
		<IconButton
			size="sm"
			label={`Remove ${name}`}
			icon={<X aria-hidden="true" className="size-3.5" />}
			onClick={onRemove}
		/>
	);
}

/** A file's row, tinted when its upload failed. */
const fileRow = cva(
	"group relative flex min-h-11 flex-col justify-center overflow-hidden rounded-md border py-1.5 ps-1.5 pe-1 transition-colors",
	{
		variants: {
			failed: {
				true: "border-danger/35 bg-diff-remove",
				false: "border-hairline hover:bg-hairline-soft",
			},
		},
	},
);

/** The row's ×: on hover or focus; none once failed. */
const actionSlot = cva("shrink-0 transition-opacity", {
	variants: {
		failed: {
			true: "hidden",
			false: "opacity-0 focus-within:opacity-100 group-hover:opacity-100",
		},
	},
});

/**
 * One file: its tile, its name over its words, its action; an upload's bar or failure as
 * `children`. A file in the library (`assetId`) opens in the viewer with a click.
 */
function FileRow({
	name,
	meta,
	mime,
	picture,
	action,
	assetId = null,
	failed = false,
	children,
}: {
	name: string;
	meta: string;
	mime: string;
	picture: string | null;
	action: ReactNode;
	assetId?: AssetId | null;
	failed?: boolean;
	children?: ReactNode;
}) {
	const [open, setOpen] = useState(false);
	return (
		<div className={fileRow({ failed })}>
			<div className="flex items-center gap-3">
				<Opener name={name} assetId={assetId} onOpen={() => setOpen(true)}>
					<Tile name={name} mime={mime} picture={picture} />
					<span className="flex min-w-0 flex-col">
						<span dir="auto" className="truncate text-body-md text-ink">
							{name}
						</span>
						<span className={metaLine({ failed })}>{meta}</span>
					</span>
				</Opener>
				<span className={actionSlot({ failed })}>{action}</span>
			</div>
			{children}
			<Preview assetId={assetId} open={open} onClose={() => setOpen(false)} />
		</div>
	);
}

/** A row's tile and name: a button when the file is in the library. */
function Opener({
	name,
	assetId,
	onOpen,
	children,
}: {
	name: string;
	assetId: AssetId | null;
	onOpen: () => void;
	children: ReactNode;
}) {
	if (assetId === null) {
		return <span className="flex min-w-0 flex-1 items-center gap-3">{children}</span>;
	}
	return (
		<button
			type="button"
			onClick={onOpen}
			aria-label={`Open ${name}`}
			className="flex min-w-0 flex-1 cursor-pointer items-center gap-3 rounded-sm text-start outline-none focus-visible:outline-2 focus-visible:outline-accent focus-visible:outline-offset-2"
		>
			{children}
		</button>
	);
}

/** The file in Content › Assets' viewer, read from the library as it opens. */
function Preview({
	assetId,
	open,
	onClose,
}: {
	assetId: AssetId | null;
	open: boolean;
	onClose: () => void;
}) {
	if (!open || assetId === null) return null;
	return <Viewing assetId={assetId} onClose={onClose} />;
}

function Viewing({ assetId, onClose }: { assetId: AssetId; onClose: () => void }) {
	const [asset] = useCommand(() => api.asset(assetId), assetId, { topics: ["assets"] });
	if (asset.state !== "ready" || asset.data === null) return null;
	return (
		<FileViewer
			assetId={assetId}
			file={asset.data}
			alt={altOf(asset.data)}
			open
			onOpenChange={(next) => {
				if (!next) onClose();
			}}
		/>
	);
}

const metaLine = cva("truncate text-body-sm", {
	variants: {
		failed: { true: "text-error-deep", false: "text-fg-tertiary" },
	},
});

/** An image's own picture, cropped square; else its kind's icon, in a tile of the same size. */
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

/**
 * "Add files", DESIGN.md's ghost button (📎 before its label): opens the library's picker under
 * it, whose picks go in the draft; its "Upload from computer" closes it and opens the system's
 * picker, each file chosen showing its upload at once (`onChoose`).
 */
function AddFiles({
	onPick,
	onChoose,
}: {
	onPick: (embeds: Embed[]) => void;
	onChoose: (media: boolean) => void;
}) {
	/** The button the picker opened under, while it is open; none while closed. */
	const [pickerAnchor, setPickerAnchor] = useState<HTMLElement | null>(null);
	return (
		<>
			<Button
				variant="ghost"
				icon={<Paperclip />}
				onClick={(event) => setPickerAnchor(event.currentTarget)}
				className="ms-2 self-start"
			>
				Add files
			</Button>
			<Picking
				anchor={pickerAnchor}
				onPick={(embeds) => {
					setPickerAnchor(null);
					onPick(embeds);
				}}
				onChoose={onChoose}
				onClose={() => setPickerAnchor(null)}
			/>
		</>
	);
}

/** The library's picker, while open (`anchor`, the button it opened under), under that button. */
function Picking({
	anchor,
	onPick,
	onChoose,
	onClose,
}: {
	anchor: HTMLElement | null;
	onPick: (embeds: Embed[]) => void;
	onChoose: (media: boolean) => void;
	onClose: () => void;
}) {
	if (anchor === null) return null;
	return (
		<Picker
			library={library}
			kind={null}
			anchor={() => anchor.getBoundingClientRect()}
			onPick={onPick}
			onChoose={onChoose}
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
