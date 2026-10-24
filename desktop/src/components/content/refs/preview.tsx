import { safeAsync } from "@xsocial/common";
import { Button, IconButton, Skeleton, sizeOf, Viewer } from "@xsocial/ui";
import { Download } from "lucide-react";
import { useState } from "react";

import { api, assetUrl, type Ref, type RefFile } from "@/api";
import { altOf, FileKindIcon } from "@/components/content/refs/row";
import { type Loaded, useCommand } from "@/hooks/command";
import { toast } from "@/toasts";

// The most characters of a text file shown: the start of a long log or export.
const MAX_TEXT = 200_000;

// How a file is looked at in the window, by its type; none for one the window can't show (a
// deck, an archive), which is downloaded to open in its own app.
export type Look = "image" | "video" | "pdf" | "text";

// How a file of type `mime` is looked at; null for one the window can't show.
//
// | mime                                          | look  |
// | --------------------------------------------- | ----- |
// | image/png, image/svg+xml                      | image |
// | video/mp4, video/quicktime                    | video |
// | application/pdf                               | pdf   |
// | text/plain, text/csv, text/markdown           | text  |
// | application/json, application/ld+json        | text  |
// | application/vnd.ms-powerpoint, application/zip | none |
export function lookOf(mime: string): Look | null {
	const type = mime.toLowerCase();
	if (type.startsWith("image/")) return "image";
	if (type.startsWith("video/")) return "video";
	if (type === "application/pdf") return "pdf";
	if (type.startsWith("text/")) return "text";
	if (type === "application/json" || type.endsWith("+json")) return "text";
	if (type === "application/xml" || type.endsWith("+xml")) return "text";
	return null;
}

// What a file is, after its name in the viewer's bar: "2.4 MB · application/pdf".
export function detailOf(file: RefFile): string {
	return `${sizeOf(file.bytes)} · ${file.mime}`;
}

// A file ref's file, looked at whole over the window (`Viewer`), with Download in its bar;
// nothing for a ref whose file is gone from the library.
export function FilePreview({
	saved,
	open,
	onOpenChange,
}: {
	saved: Ref;
	open: boolean;
	onOpenChange: (open: boolean) => void;
}) {
	const { assetId, file } = saved;
	if (assetId === null || file === null) return null;
	return (
		<Viewer
			open={open}
			onOpenChange={onOpenChange}
			title={file.name}
			detail={detailOf(file)}
			actions={<DownloadButton assetId={assetId} />}
		>
			<Previewed saved={saved} file={file} assetId={assetId} />
		</Viewer>
	);
}

// The file as its type shows: an image whole, a video playing, a PDF in the system's own viewer,
// a text file as text; any other, what it is and the way to download it.
function Previewed({ saved, file, assetId }: { saved: Ref; file: RefFile; assetId: string }) {
	const url = assetUrl(assetId);
	const look = lookOf(file.mime);
	if (look === "image") {
		return <img src={url} alt={altOf(saved)} className="size-full object-contain p-6" />;
	}
	if (look === "video") {
		return (
			// biome-ignore lint/a11y/useMediaCaption: a reference clip comes with no caption track.
			<video src={url} controls autoPlay aria-label={file.name} className="size-full p-6" />
		);
	}
	if (look === "pdf") return <iframe src={url} title={file.name} className="size-full border-0" />;
	if (look === "text") return <TextShown url={url} />;
	return <NoPreview file={file} assetId={assetId} />;
}

// A text file as text, in a fixed-width font, its lines kept; its start only past MAX_TEXT
// characters, saying so. Its lines' shape while it loads.
function TextShown({ url }: { url: string }) {
	const [text] = useCommand(() => textAt(url), url);
	return <TextState text={text} />;
}

function TextState({ text }: { text: Loaded<string> }) {
	if (text.state === "loading") return <TextSkeleton />;
	if (text.state === "failed") {
		return <p className="text-body-md text-mute">This file can't be shown right now.</p>;
	}
	return (
		<pre
			dir="auto"
			className="size-full overflow-auto whitespace-pre-wrap p-6 font-mono text-body-sm text-ink"
		>
			{text.data}
		</pre>
	);
}

// The text of the file at `url`, its first MAX_TEXT characters with a line saying the rest is
// left out: a 300,000-character file shows 200,000, then "… (100,000 more characters)".
async function textAt(url: string): Promise<string> {
	const response = await fetch(url);
	if (!response.ok) throw new Error(`The file couldn't be read (${response.status}).`);
	const text = await response.text();
	if (text.length <= MAX_TEXT) return text;
	const more = (text.length - MAX_TEXT).toLocaleString("en-US");
	return `${text.slice(0, MAX_TEXT)}\n\n… (${more} more characters: download it to read it all)`;
}

function TextSkeleton() {
	return (
		<div className="flex size-full flex-col gap-2 p-6">
			<span className="sr-only">Loading the file</span>
			<Skeleton className="h-4 w-2/3" />
			<Skeleton className="h-4 w-1/2" />
			<Skeleton className="h-4 w-3/5" />
		</div>
	);
}

// A file the window can't show (a deck, an archive): what it is, and Download, to open it in its
// own app.
//
//               📄
//      No preview for deck.key
//   Download it to open it in its own app.
//            (⤓ Download)
function NoPreview({ file, assetId }: { file: RefFile; assetId: string }) {
	return (
		<div className="flex flex-col items-center gap-1 p-6 text-center">
			<FileKindIcon mime={file.mime} className="mb-2 size-8 text-faint" />
			<p dir="auto" className="text-label-sm text-ink">
				No preview for {file.name}
			</p>
			<p className="text-body-sm text-mute">Download it to open it in its own app.</p>
			<div className="mt-3">
				<DownloadAction assetId={assetId} />
			</div>
		</div>
	);
}

// Download, as an icon in a bar: saves the file to the user's Downloads folder.
export function DownloadButton({ assetId }: { assetId: string }) {
	const [saving, setSaving] = useState(false);
	return (
		<IconButton
			label="Download"
			hint="Saves it to your Downloads folder"
			icon={<Download aria-hidden="true" className="size-4" />}
			disabled={saving}
			onClick={async () => {
				setSaving(true);
				await download(assetId);
				setSaving(false);
			}}
		/>
	);
}

// Download, as a button with its word, busy while the file is saved.
function DownloadAction({ assetId }: { assetId: string }) {
	const [saving, setSaving] = useState(false);
	return (
		<Button
			variant="primary"
			busy={saving}
			onClick={async () => {
				setSaving(true);
				await download(assetId);
				setSaving(false);
			}}
		>
			<Download aria-hidden="true" className="size-4" />
			Download
		</Button>
	);
}

// Saves the asset `assetId` to Downloads, natively, and says where: "Saved deck (1).pdf to
// Downloads."; a failure says why.
async function download(assetId: string) {
	const saved = await safeAsync(() => api.downloadAsset(assetId));
	if (saved.errored()) return toast(saved.error().message);
	toast(`Saved ${fileName(saved.unwrap())} to Downloads.`);
}

// A path's last part, on any system: "/Users/jane/Downloads/deck (1).pdf" → "deck (1).pdf";
// "C:\Users\jane\Downloads\deck.pdf" → "deck.pdf".
export function fileName(path: string): string {
	const last = path.split(/[\\/]/).at(-1);
	if (last === undefined || last === "") return path;
	return last;
}
