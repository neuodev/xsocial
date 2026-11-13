import type { AssetId } from "@xsocial/common";
import { IconButton } from "@xsocial/ui";
import { Eye, Globe, Link2, type LucideIcon, Type } from "lucide-react";
import { useRef, useState } from "react";

import { api, assetUrl, type Ref, type RefChange, type RefFile, toastFailure } from "@/api";
import { DownloadButton, metaOf } from "@/components/content/refs/preview";
import { altOf, FileKindIcon } from "@/components/content/refs/row";

// What a file ref says, each a property the user writes in place, Linear-style: its icon, its
// name, and what an empty one invites.
const PROPERTIES: { field: Field; label: string; icon: LucideIcon; placeholder: string }[] = [
	{ field: "title", label: "Title", icon: Type, placeholder: "Add a title" },
	{ field: "url", label: "Link", icon: Link2, placeholder: "Add a link" },
	{ field: "source", label: "Source", icon: Globe, placeholder: "Add a source" },
];

type Field = "title" | "url" | "source";

// A file ref in its peek: the file, as its kind shows (an image whole, a video playing in place,
// any other file as one attachment row), opening whole over the window (`onPreview`) when the
// image or the row is clicked; then what the user says of it, each property written where it
// shows and saved as they leave it.
//
//   ┌──────────────────────────────────────────────────┐
//   │ [▤]  invite.ics  1 KB · ICS              [👁][⤓] │  ← the actions on hover
//   └──────────────────────────────────────────────────┘
//   T  Title       ICS file
//   🔗 Link        Add a link            ← faint, until written
//   🌐 Source      Add a source
export function FileShown({ saved, onPreview }: { saved: Ref; onPreview: () => void }) {
	return (
		<article className="flex flex-col gap-4">
			<Shown saved={saved} onPreview={onPreview} />
			<dl className="flex flex-col">
				{PROPERTIES.map((property) => (
					<Property
						key={property.field}
						saved={saved}
						field={property.field}
						label={property.label}
						icon={property.icon}
						placeholder={property.placeholder}
					/>
				))}
			</dl>
		</article>
	);
}

// The file as its kind shows; nothing when it is gone from the library.
function Shown({ saved, onPreview }: { saved: Ref; onPreview: () => void }) {
	const { assetId, file } = saved;
	if (assetId === null || file === null) return null;
	if (file.kind === "image") {
		return <Picture saved={saved} url={assetUrl(assetId)} onPreview={onPreview} />;
	}
	if (file.kind === "video") return <Video file={file} url={assetUrl(assetId)} />;
	return <Attachment file={file} assetId={assetId} onPreview={onPreview} />;
}

// The image, whole, as tall as it fits, described as its row's is (`altOf`), opening over the
// window when clicked; nothing when it can't be loaded.
function Picture({ saved, url, onPreview }: { saved: Ref; url: string; onPreview: () => void }) {
	const [broken, setBroken] = useState(false);
	if (broken) return null;
	return (
		<button
			type="button"
			aria-label="Preview the image"
			onClick={onPreview}
			className="cursor-zoom-in rounded-md focus-visible:outline-2 focus-visible:outline-primary"
		>
			<img
				src={url}
				alt={altOf(saved)}
				onError={() => setBroken(true)}
				className="max-h-112 w-full rounded-md border border-hairline bg-canvas object-contain"
			/>
		</button>
	);
}

// The video, played where it is, its first frame shown until played; named by its file.
function Video({ file, url }: { file: RefFile; url: string }) {
	return (
		// biome-ignore lint/a11y/useMediaCaption: a reference clip comes with no caption track.
		<video
			src={url}
			controls
			preload="metadata"
			aria-label={file.name}
			className="max-h-112 w-full rounded-md bg-ink"
		/>
	);
}

// Any other file (a PDF, a calendar invite, a deck), as Linear shows an attachment: one compact
// row, its kind's icon in a small tile, its name, its size and type in faint, and Preview and
// Download as icons on hover. A click on the row previews it.
//
//   [▤]  invite.ics  1 KB · ICS                                   [👁] [⤓]
function Attachment({
	file,
	assetId,
	onPreview,
}: {
	file: RefFile;
	assetId: AssetId;
	onPreview: () => void;
}) {
	return (
		<div className="group flex h-12 items-center gap-3 rounded-md border border-hairline px-2 transition-colors hover:bg-hairline-soft">
			<span className="flex size-8 shrink-0 items-center justify-center rounded-sm border border-hairline bg-canvas">
				<FileKindIcon mime={file.mime} className="size-4 text-mute" />
			</span>
			<button
				type="button"
				onClick={onPreview}
				className="flex min-w-0 flex-1 cursor-pointer items-baseline gap-2 self-stretch text-start focus-visible:outline-none"
			>
				<span className="flex min-w-0 items-baseline gap-2 self-center">
					<span dir="auto" className="truncate text-body-md text-ink">
						{file.name}
					</span>
					<span className="shrink-0 text-body-sm text-faint">{metaOf(file)}</span>
				</span>
			</button>
			<span className="flex shrink-0 items-center opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
				<IconButton
					size="sm"
					label="Preview"
					icon={<Eye aria-hidden="true" className="size-3.5" />}
					onClick={onPreview}
				/>
				<DownloadButton assetId={assetId} size="sm" />
			</span>
		</div>
	);
}

// One property, as a row of Linear's properties: its icon and name in grey, and a field holding
// what it says, the same size, quiet until hovered or written in. Enter or leaving it saves what
// changed (trimmed; emptied, it is taken off); Escape puts back what it said and leaves, saving
// nothing. A change refused (an address that isn't one) goes back, its toast saying why.
function Property({
	saved,
	field,
	label,
	icon: Icon,
	placeholder,
}: {
	saved: Ref;
	field: Field;
	label: string;
	icon: LucideIcon;
	placeholder: string;
}) {
	const kept = saying(saved, field);
	const [text, setText] = useState(kept);
	// Set by Escape for the leaving it causes, which then saves nothing: the field already says
	// what it said, but its state is only read anew after it leaves.
	const cancelled = useRef(false);

	async function save() {
		// Left by Escape, or unchanged ("  Stripe " for "Stripe"): nothing to save.
		if (cancelled.current) {
			cancelled.current = false;
			return;
		}
		const written = text.trim();
		if (written === kept) return setText(kept);

		// Written; refused, the field goes back to what it said.
		const changed = await toastFailure(
			api.updateRef({ id: saved.id, change: changeOf(field, written) }),
		);
		if (!changed) setText(kept);
	}

	return (
		<div className="flex h-8 items-center gap-2">
			<dt className="flex w-24 shrink-0 items-center gap-2 text-body-md text-mute">
				<Icon aria-hidden="true" className="size-3.5 shrink-0" />
				{label}
			</dt>
			<dd className="min-w-0 flex-1">
				<input
					type="text"
					dir="auto"
					aria-label={label}
					value={text}
					placeholder={placeholder}
					onChange={(event) => setText(event.currentTarget.value)}
					onBlur={save}
					onKeyDown={(event) => {
						if (event.key === "Enter") event.currentTarget.blur();
						if (event.key === "Escape") {
							cancelled.current = true;
							setText(kept);
							event.currentTarget.blur();
						}
					}}
					className="h-7 w-full truncate rounded-sm bg-transparent px-2 text-body-md text-ink placeholder:text-faint hover:bg-hairline-soft focus:bg-hairline-soft focus:outline-none"
				/>
			</dd>
		</div>
	);
}

// What a property says now, as its field starts: "" for nothing said.
function saying(saved: Ref, field: Field): string {
	const value = saved[field];
	if (value === null) return "";
	return value;
}

// The change of one property: what was written, "" taking it off.
//
// | field  | written                | change                               |
// | ------ | ---------------------- | ------------------------------------ |
// | title  | "Stripe pricing"       | { title: "Stripe pricing" }          |
// | url    | ""                     | { url: "" } (the address taken off)  |
export function changeOf(field: Field, written: string): RefChange {
	if (field === "title") return { title: written };
	if (field === "url") return { url: written };
	return { source: written };
}
