import { type NodeViewProps, NodeViewWrapper } from "@tiptap/react";
import { safeAsync } from "@xsocial/common";
import { cx } from "class-variance-authority";
import { FileText, ImageOff } from "lucide-react";
import { createContext, useContext, useEffect, useState } from "react";

import { altOf, assetId, type Embed, type Library, onTheWeb, sizeOf } from "@/editor/embed";
import { Skeleton } from "@/skeleton";

// The library the editor around a block reaches, for its view to find its asset; null for an
// editor given none, whose embeds of the library can't be shown.
export const LibraryContext = createContext<Library | null>(null);

// An asset block as it shows (asset.ts), decided by what it embeds, a ring around it when
// selected:
//
//   ┌──────────────────────────────┐
//   │ (the image)                  │   an image, or a video playable where it is
//   └──────────────────────────────┘
//   ┌──────────────────────────────┐
//   │ 📄 plan.pdf                  │   a file
//   │    2.4 MB · application/pdf  │
//   └──────────────────────────────┘
//
// While its file goes up, or its asset is looked up, it is a block in an image's shape.
export function AssetView({ node, selected }: NodeViewProps) {
	return (
		<NodeViewWrapper
			data-drag-handle=""
			className={cx("rounded-md", selected && "outline-2 outline-link outline-offset-2")}
		>
			<Shown
				src={textOf(node.attrs.src)}
				name={nameOf(node.attrs.name)}
				uploading={textOf(node.attrs.upload) !== null}
			/>
		</NodeViewWrapper>
	);
}

// A string attribute's text; null when it has none (unset, empty).
export function textOf(value: unknown): string | null {
	if (typeof value !== "string" || value === "") return null;
	return value;
}

// An embed's name, the text in its brackets: empty when it has none, as markdown allows
// (`![](https://acme.com/a.jpg)`).
export function nameOf(value: unknown): string {
	if (typeof value !== "string") return "";
	return value;
}

function Shown({ src, name, uploading }: { src: string | null; name: string; uploading: boolean }) {
	if (uploading) return <Placeholder label={`Adding ${name}`} />;
	if (src === null) return <Missing name={name} />;
	const id = assetId(src);
	if (id !== null) return <Stored id={id} name={name} />;
	if (onTheWeb(src)) return <Picture url={src} alt={name} />;
	return <Missing name={name} />;
}

// A block in an image's shape, while what it shows is on its way.
function Placeholder({ label }: { label: string }) {
	return <Skeleton className="h-48 w-full rounded-md" label={label} />;
}

// What looking up an asset came to, for the id it was looked up for: found (null once removed),
// or failed (the library out of reach).
type Found = { id: string; embed: Embed | null } | { id: string; failed: true };

// An asset of the library, once found: an image, a video or a file.
function Stored({ id, name }: { id: string; name: string }) {
	const library = useContext(LibraryContext);
	const [found, setFound] = useState<Found | null>(null);

	useEffect(() => {
		if (library === null) return;
		let current = true;
		safeAsync(() => library.find(id)).then((result) => {
			if (!current) return;
			if (result.succeeded()) setFound({ id, embed: result.unwrap() });
			else setFound({ id, failed: true });
		});
		return () => {
			current = false;
		};
	}, [library, id]);

	if (library === null) return <Unshown name={name} />;
	if (found === null || found.id !== id) return <Placeholder label={`Loading ${name}`} />;
	if ("failed" in found) return <Unshown name={name} />;
	if (found.embed === null) return <Missing name={name} />;
	return <Asset embed={found.embed} />;
}

function Asset({ embed }: { embed: Embed }) {
	if (embed.kind === "image") return <Picture url={embed.url} alt={altOf(embed)} />;
	if (embed.kind === "video") return <Video embed={embed} />;
	return <FileCard embed={embed} />;
}

function Picture({ url, alt }: { url: string; alt: string }) {
	return <img src={url} alt={alt} draggable={false} className="max-h-[36rem] rounded-md" />;
}

// A video, playable where it is, its first frame shown until played.
function Video({ embed }: { embed: Embed }) {
	return (
		// biome-ignore lint/a11y/useMediaCaption: the org's clips have no caption track to give.
		<video
			src={embed.url}
			controls
			preload="metadata"
			aria-label={altOf(embed)}
			className="max-h-[36rem] w-full rounded-md bg-ink"
		/>
	);
}

// A file that isn't an image or a video: its name, size and type, on a card.
function FileCard({ embed }: { embed: Embed }) {
	return (
		<div className="flex items-center gap-3 rounded-md border border-hairline bg-canvas p-3">
			<FileText aria-hidden="true" className="size-5 shrink-0 text-mute" />
			<div className="flex min-w-0 flex-col">
				<span dir="auto" className="truncate text-label-sm text-ink">
					{embed.name}
				</span>
				<span className="truncate text-body-sm text-mute">
					{sizeOf(embed.bytes)} · {embed.mime}
				</span>
			</div>
		</div>
	);
}

// An embed whose asset is gone from the library, or whose address can't be shown.
function Missing({ name }: { name: string }) {
	return <Notice name={name} says="isn't in the library anymore" />;
}

// An embed of the library that can't be shown now: the library out of reach.
function Unshown({ name }: { name: string }) {
	return <Notice name={name} says="can't be shown right now" />;
}

// A dashed card saying why an embed doesn't show, by its name.
//
//   ┌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌┐
//   ╎ ⊘ team.png isn't in the library anymore ╎
//   └╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌┘
function Notice({ name, says }: { name: string; says: string }) {
	return (
		<div className="flex items-center gap-3 rounded-md border border-hairline border-dashed p-3 text-body-sm text-mute">
			<ImageOff aria-hidden="true" className="size-5 shrink-0" />
			<span dir="auto" className="truncate">
				<Named name={name} /> {says}
			</span>
		</div>
	);
}

// An embed's name in a sentence; "This asset" when it has none.
function Named({ name }: { name: string }) {
	if (name === "") return "This asset";
	return <span className="text-ink">{name}</span>;
}
