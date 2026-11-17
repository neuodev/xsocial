import { type AssetId, safe } from "@xsocial/common";
import { Button, IconButton, Skeleton, sizeOf, Unavailable, Viewer } from "@xsocial/ui";
import { Download } from "lucide-react";
import { useState } from "react";

import { api, assetUrl, type Ref, type RefFile } from "@/api";
import { altOf, FileKindIcon } from "@/components/content/refs/row";
import { type Loaded, useCommand } from "@/hooks/command";
import { toast, toastDone } from "@/toasts";

// The most characters of a text file shown: the start of a long log or export.
const MAX_TEXT = 200_000;

// How a file is looked at in the window, by its type; none for one the window can't show (a
// deck, an archive), which is downloaded to open in its own app.
export type Look = "image" | "video" | "audio" | "pdf" | "text";

// The extensions of files read as text whatever type they came with: the library types a file
// it has no name for (a log, a script) as `application/octet-stream`.
const TEXT_EXTENSIONS = new Set([
	"log",
	"txt",
	"md",
	"markdown",
	"csv",
	"tsv",
	"json",
	"jsonl",
	"ndjson",
	"yaml",
	"yml",
	"toml",
	"ini",
	"conf",
	"env",
	"xml",
	"html",
	"htm",
	"css",
	"js",
	"mjs",
	"ts",
	"tsx",
	"jsx",
	"py",
	"rb",
	"go",
	"rs",
	"java",
	"sh",
	"sql",
	"ics",
	"srt",
	"vtt",
]);

// How the file `name` of type `mime` is looked at: by its type, else, for a type that says
// nothing of it, by its name's extension; null for one the window can't show.
//
// | mime                          | name            | look  |
// | ----------------------------- | --------------- | ----- |
// | image/png, image/svg+xml      | any             | image |
// | video/mp4, video/quicktime    | any             | video |
// | audio/mpeg                    | any             | audio |
// | application/pdf               | any             | pdf   |
// | text/csv, application/json    | any             | text  |
// | application/octet-stream      | canary-17.log   | text  |
// | application/octet-stream      | build.yml       | text  |
// | application/zip               | site.zip        | none  |
// | application/vnd.ms-powerpoint | deck.ppt        | none  |
export function lookOf(mime: string, name: string): Look | null {
	const type = mime.toLowerCase();
	if (type.startsWith("image/")) return "image";
	if (type.startsWith("video/")) return "video";
	if (type.startsWith("audio/")) return "audio";
	if (type === "application/pdf") return "pdf";
	if (type.startsWith("text/")) return "text";
	if (type === "application/json" || type.endsWith("+json")) return "text";
	if (type === "application/xml" || type.endsWith("+xml")) return "text";
	if (TEXT_EXTENSIONS.has(extensionOf(name))) return "text";
	return null;
}

// A file name's extension, lower-cased: "canary.LOG" → "log"; "" for one without (".env" is a
// name, not an extension).
function extensionOf(name: string): string {
	const dot = name.lastIndexOf(".");
	if (dot <= 0) return "";
	return name.slice(dot + 1).toLowerCase();
}

// A file's size and type, after its name (in the viewer's bar, in its attachment row): "1 KB ·
// ICS", by its name's extension; its size alone for a name with none.
//
// | file                          | meta          |
// | ----------------------------- | ------------- |
// | invite.ics, 512 bytes         | 1 KB · ICS    |
// | Q3 deck.final.pdf, 2.4 MB     | 2.4 MB · PDF  |
// | README, 2 KB                  | 2 KB          |
export function metaOf(file: RefFile): string {
	const extension = extensionOf(file.name).toUpperCase();
	if (extension === "") return sizeOf(file.bytes);
	return `${sizeOf(file.bytes)} · ${extension}`;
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
		<FileViewer
			assetId={assetId}
			file={file}
			alt={altOf(saved)}
			open={open}
			onOpenChange={onOpenChange}
		/>
	);
}

// A file of the library, looked at whole over the window (`Viewer`), with Download in its bar:
// a ref's (`FilePreview`), or the library's own (Content › Assets). `alt` says what an image
// shows.
export function FileViewer({
	assetId,
	file,
	alt,
	open,
	onOpenChange,
}: {
	assetId: AssetId;
	file: RefFile;
	alt: string;
	open: boolean;
	onOpenChange: (open: boolean) => void;
}) {
	return (
		<Viewer
			open={open}
			onOpenChange={onOpenChange}
			title={file.name}
			detail={metaOf(file)}
			actions={<DownloadButton assetId={assetId} />}
		>
			<Previewed file={file} assetId={assetId} alt={alt} />
		</Viewer>
	);
}

// The file as its type shows: an image whole, a video or a sound playing, a PDF in the system's
// own viewer, a text file as text; any other, what it is and the way to download it.
function Previewed({ file, assetId, alt }: { file: RefFile; assetId: AssetId; alt: string }) {
	const url = assetUrl(assetId);
	const look = lookOf(file.mime, file.name);
	if (look === "image") {
		return <img src={url} alt={alt} className="size-full object-contain p-6" />;
	}
	if (look === "video") {
		return (
			// biome-ignore lint/a11y/useMediaCaption: a reference clip comes with no caption track.
			<video src={url} controls autoPlay aria-label={file.name} className="size-full p-6" />
		);
	}
	if (look === "audio") {
		return (
			// biome-ignore lint/a11y/useMediaCaption: a reference recording comes with no caption track.
			<audio src={url} controls autoPlay aria-label={file.name} className="w-full max-w-md" />
		);
	}
	if (look === "pdf") return <iframe src={url} title={file.name} className="size-full border-0" />;
	if (look === "text") return <TextShown url={url} />;
	return <NoPreview file={file} assetId={assetId} />;
}

// A text file as text, in a fixed-width font, its lines kept; its start only past MAX_TEXT
// characters, saying so. Its lines' shape while it loads.
function TextShown({ url }: { url: string }) {
	const [fileText] = useCommand(() => textAt(url), url, { topics: [] });
	return <TextState text={fileText} />;
}

function TextState({ text }: { text: Loaded<string> }) {
	if (text.state === "loading") return <TextSkeleton />;
	if (text.state === "failed") return <Unavailable what="this file" />;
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

// A file the window can't show (a deck, an archive), quietly, as Linear says so: its kind's icon
// in a small tile, that there is no preview, its size and type in grey (its name is in the bar
// above already), and Download, to open it in its own app.
//
//                [▤]
//        No preview available
//          2.4 MB · KEY
//          (⤓ Download)
function NoPreview({ file, assetId }: { file: RefFile; assetId: AssetId }) {
	return (
		<div className="flex max-w-sm flex-col items-center gap-1 p-6 text-center">
			<span className="mb-2 flex size-10 items-center justify-center rounded-md border border-hairline bg-canvas-elevated">
				<FileKindIcon mime={file.mime} className="size-5 text-mute" />
			</span>
			<p className="text-label-sm text-ink">No preview available</p>
			<p className="text-body-sm text-mute">{metaOf(file)}</p>
			<div className="mt-4">
				<DownloadAction assetId={assetId} />
			</div>
		</div>
	);
}

// Download, as an icon in a bar (or, `sm`, in a row): saves the file to the user's Downloads
// folder.
export function DownloadButton({ assetId, size }: { assetId: AssetId; size?: "sm" }) {
	const [saving, setSaving] = useState(false);
	return (
		<IconButton
			label="Download"
			hint="Saves it to your Downloads folder"
			size={size}
			icon={<Download aria-hidden="true" className={iconSize(size)} />}
			disabled={saving}
			onClick={async () => {
				setSaving(true);
				await download(assetId);
				setSaving(false);
			}}
		/>
	);
}

// The icon's size for a button's: 14px in a small one, 16px otherwise, as DESIGN.md's icon
// buttons hold them.
function iconSize(size: "sm" | undefined): string {
	if (size === "sm") return "size-3.5";
	return "size-4";
}

// Download, as a quiet button with its icon and word on one line, busy while the file is saved.
function DownloadAction({ assetId }: { assetId: AssetId }) {
	const [saving, setSaving] = useState(false);
	return (
		<Button
			variant="ghost"
			busy={saving}
			className="flex items-center gap-1.5"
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
export async function download(assetId: AssetId) {
	const saved = await safe(() => api.downloadAsset(assetId));
	if (saved.errored()) return toast(saved.error().message);
	toastDone(`Saved ${fileName(saved.unwrap())} to Downloads.`);
}

// A path's last part, on any system: "/Users/jane/Downloads/deck (1).pdf" → "deck (1).pdf";
// "C:\Users\jane\Downloads\deck.pdf" → "deck.pdf".
export function fileName(path: string): string {
	const last = path.split(/[\\/]/).at(-1);
	if (last === undefined || last === "") return path;
	return last;
}
