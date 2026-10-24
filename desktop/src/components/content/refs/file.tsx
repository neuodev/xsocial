import { useRef, useState } from "react";

import { api, assetUrl, attempt, type Ref, type RefChange, type RefFile } from "@/api";
import { detailOf } from "@/components/content/refs/preview";
import { altOf, FileKindIcon } from "@/components/content/refs/row";

// What a file ref says, each a property the user writes in place, Linear-style.
const PROPERTIES = [
	{ field: "title", label: "Title", placeholder: "What it is" },
	{ field: "url", label: "Link", placeholder: "The post or page it goes with" },
	{ field: "source", label: "Source", placeholder: "Where it comes from" },
] as const;

type Field = (typeof PROPERTIES)[number]["field"];

// A file ref in its peek: the file, as its kind shows (an image whole, a video playing in place,
// any other file as a card), opening whole over the window (`onPreview`) when the image or the
// card is clicked; then what the user says of it, each property written where it shows and
// saved as they leave it.
//
//   ┌──────────────────────────────────────────┐
//   │      (the image, the video, or 📄 deck.pdf · 2.4 MB · application/pdf)
//   └──────────────────────────────────────────┘
//   Title    Stripe's pricing page
//   Link     https://stripe.com/pricing
//   Source   Where it comes from        ← grey, until written
export function FileShown({ saved, onPreview }: { saved: Ref; onPreview: () => void }) {
	return (
		<article className="flex flex-col gap-5">
			<Shown saved={saved} onPreview={onPreview} />
			<dl className="flex flex-col">
				{PROPERTIES.map((property) => (
					<Property
						key={property.field}
						saved={saved}
						field={property.field}
						label={property.label}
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
	return <FileCard file={file} onPreview={onPreview} />;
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

// Any other file (a PDF, a deck), as a card: its kind's icon, its name, its size and type,
// opening over the window when clicked.
//
//   📄  deck.pdf                                               Preview
//       2.4 MB · application/pdf
function FileCard({ file, onPreview }: { file: RefFile; onPreview: () => void }) {
	return (
		<button
			type="button"
			onClick={onPreview}
			className="group flex cursor-pointer items-center gap-3 rounded-md border border-hairline bg-canvas p-4 text-start transition-colors hover:bg-hairline-soft focus-visible:outline-2 focus-visible:outline-primary"
		>
			<FileKindIcon mime={file.mime} className="size-6 shrink-0 text-mute" />
			<span className="flex min-w-0 flex-1 flex-col">
				<span dir="auto" className="truncate text-label-sm text-ink">
					{file.name}
				</span>
				<span className="truncate text-body-sm text-mute">{detailOf(file)}</span>
			</span>
			<span className="shrink-0 text-body-sm text-mute group-hover:text-ink">Preview</span>
		</button>
	);
}

// One property: its name, and a field holding what it says, quiet until hovered or written in.
// Enter or leaving it saves what changed (trimmed; emptied, it is taken off); Escape puts back
// what it said and leaves, saving nothing. A change refused (an address that isn't one) goes
// back, its toast saying why.
function Property({
	saved,
	field,
	label,
	placeholder,
}: {
	saved: Ref;
	field: Field;
	label: string;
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
		const changed = await attempt(() =>
			api.updateRef({ id: saved.id, change: changeOf(field, written) }),
		);
		if (!changed) setText(kept);
	}

	return (
		<div className="flex min-h-9 items-center gap-4">
			<dt className="w-16 shrink-0 text-body-sm text-mute">{label}</dt>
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
					className="-mx-2 h-8 w-full rounded-sm bg-transparent px-2 text-body-md text-ink placeholder:text-faint hover:bg-hairline-soft focus:bg-hairline-soft focus:outline-none"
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
