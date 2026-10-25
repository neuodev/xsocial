import { Button, IconButton, Skeleton } from "@xsocial/ui";
import { FileText, Folder as FolderIcon, Link2, RefreshCw, X } from "lucide-react";
import { type FormEvent, type ReactNode, useState } from "react";

import {
	api,
	attempt,
	type Folder,
	type Knowledge as KnowledgeData,
	type KnowledgeFile,
	type Link,
} from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Block, Group } from "@/components/settings/card";
import { ago, fileSize, plural } from "@/format";
import type { Loaded } from "@/hooks/command";

// What the AI engine searches and reads about the user while it writes for them: their own
// folders, read where they are and never changed; files uploaded into Xsocial; and links, each
// page saved once. Text files and PDFs. One group, each kind a block of it, its button beside its
// name.
//
//   What Xsocial knows about you
//   Your bio, talks, articles and notes, which Xsocial searches while it writes for you, …
//   ┌──────────────────────────────────────────────────────────────┐
//   │ Your folders                                   (Add folder)  │
//   │ ┌ 📁 About me · /Users/jane/Notes/About me · 12 files    × ┐  │
//   ├──────────────────────────────────────────────────────────────┤
//   │ Uploaded files                               (Upload files)  │
//   ├──────────────────────────────────────────────────────────────┤
//   │ Links                                                         │
//   │ [https://jane.example/about                    ] (Add link)   │
//   └──────────────────────────────────────────────────────────────┘
export function Knowledge({ knowledge }: { knowledge: Loaded<KnowledgeData> }) {
	return (
		<Group
			title="What Xsocial knows about you"
			help="Your bio, talks, articles and notes, which Xsocial searches while it writes for you, to sound like you and mention what you have really done. It reads text files and PDFs. Your folders are only read, never changed."
		>
			<KnowledgeBody knowledge={knowledge} />
		</Group>
	);
}

function KnowledgeBody({ knowledge }: { knowledge: Loaded<KnowledgeData> }) {
	if (knowledge.state === "loading") {
		return (
			<Block>
				<Skeleton className="h-48 w-full" label="Loading what Xsocial knows about you" />
			</Block>
		);
	}
	if (knowledge.state === "failed") {
		return (
			<Block>
				<Unavailable what="what Xsocial knows about you" />
			</Block>
		);
	}
	return (
		<>
			<Folders folders={knowledge.data.folders} />
			<Files files={knowledge.data.files} />
			<Links links={knowledge.data.links} />
		</>
	);
}

// One kind of knowledge, a block of the group: its name with its action beside it, then its list.
function Part({
	title,
	action,
	children,
}: {
	title: string;
	action: ReactNode;
	children: ReactNode;
}) {
	return (
		<div className="flex flex-col gap-3 px-4 py-3">
			<div className="flex items-center justify-between gap-3">
				<h3 className="text-label-sm text-ink">{title}</h3>
				{action}
			</div>
			{children}
		</div>
	);
}

// A list of items in hairline rows, or a quiet line when it has none.
function Rows({ empty, children }: { empty: string; children: ReactNode[] }) {
	if (children.length === 0) return <p className="text-body-sm text-mute">{empty}</p>;
	return (
		<ul className="divide-y divide-hairline-soft rounded-sm border border-hairline">{children}</ul>
	);
}

// One row: an icon, a name with a line under it, and its buttons.
function Row({
	icon,
	name,
	detail,
	actions,
}: {
	icon: ReactNode;
	name: ReactNode;
	detail: ReactNode;
	actions: ReactNode;
}) {
	return (
		<li className="flex items-center gap-3 px-3 py-2">
			<span className="shrink-0 text-mute">{icon}</span>
			<div className="min-w-0 flex-1">
				<div className="truncate text-label-sm text-ink">{name}</div>
				<div className="truncate text-body-sm text-mute">{detail}</div>
			</div>
			<div className="flex shrink-0 items-center gap-1">{actions}</div>
		</li>
	);
}

const ICON = "size-4";

function Folders({ folders }: { folders: Folder[] }) {
	return (
		<Part
			title="Your folders"
			action={
				<Button variant="ghost" onClick={() => attempt(api.chooseFolder)}>
					Add folder
				</Button>
			}
		>
			<Rows empty="No folder yet: add one that holds what Xsocial may read about you.">
				{folders.map((folder) => (
					<FolderRow key={folder.path} folder={folder} />
				))}
			</Rows>
		</Part>
	);
}

// "[folder] About me / /Users/jane/Notes/About me · 12 files   [×]".
function FolderRow({ folder }: { folder: Folder }) {
	return (
		<Row
			icon={<FolderIcon className={ICON} aria-hidden="true" />}
			name={<bdi title={folder.path}>{folderName(folder.path)}</bdi>}
			detail={<FolderDetail folder={folder} />}
			actions={
				<IconButton
					label="Stop reading this folder"
					icon={<X className={ICON} aria-hidden="true" />}
					onClick={() => attempt(() => api.removeFolder(folder.path))}
				/>
			}
		/>
	);
}

// A folder's last name: "/Users/jane/Notes/About me" -> "About me", "C:\Notes" -> "Notes".
function folderName(path: string): string {
	const name = path
		.split(/[\\/]/)
		.filter((part) => part !== "")
		.at(-1);
	if (name === undefined) return path;
	return name;
}

function FolderDetail({ folder }: { folder: Folder }) {
	if (!folder.found) {
		return (
			<span className="text-warning-deep">
				Not found on this computer: moved, deleted or on another one
			</span>
		);
	}
	return (
		<span title={folder.path}>
			{folder.path} · {plural(folder.files, "file", "files")}
		</span>
	);
}

function Files({ files }: { files: KnowledgeFile[] }) {
	return (
		<Part
			title="Uploaded files"
			action={
				<Button variant="ghost" onClick={() => attempt(api.chooseFiles)}>
					Upload files
				</Button>
			}
		>
			<Rows empty="No file yet: upload your CV, a bio or notes, as text or PDF.">
				{files.map((file) => (
					<FileRow key={file.name} file={file} />
				))}
			</Rows>
		</Part>
	);
}

function FileRow({ file }: { file: KnowledgeFile }) {
	return (
		<Row
			icon={<FileText className={ICON} aria-hidden="true" />}
			name={<bdi>{file.name}</bdi>}
			detail={fileSize(file.size)}
			actions={
				<IconButton
					label="Delete from Xsocial"
					icon={<X className={ICON} aria-hidden="true" />}
					onClick={() => attempt(() => api.removeFile(file.name))}
				/>
			}
		/>
	);
}

function Links({ links }: { links: Link[] }) {
	return (
		<Part title="Links" action={null}>
			<Rows empty="No link yet: add your website, an interview or a talk's page.">
				{links.map((link) => (
					<LinkRow key={link.id} link={link} />
				))}
			</Rows>
			<AddLink />
		</Part>
	);
}

// "[link] About | Jane Doe / jane.example · saved 3 days ago   [↻] [×]". The name opens the page.
// Refreshing fetches it again, which takes a few seconds, so its button holds still meanwhile.
function LinkRow({ link }: { link: Link }) {
	const [refreshing, setRefreshing] = useState(false);
	async function refresh() {
		setRefreshing(true);
		await attempt(() => api.refreshLink(link.id));
		setRefreshing(false);
	}
	return (
		<Row
			icon={<Link2 className={ICON} aria-hidden="true" />}
			name={
				<button
					type="button"
					title={link.url}
					className="max-w-full cursor-pointer truncate text-start hover:text-link hover:underline"
					onClick={() => attempt(() => api.openLink(link.url))}
				>
					<bdi>{linkName(link)}</bdi>
				</button>
			}
			detail={<LinkDetail link={link} refreshing={refreshing} />}
			actions={
				<>
					<IconButton
						label="Fetch the page again"
						icon={<RefreshCw className={ICON} aria-hidden="true" />}
						disabled={refreshing}
						onClick={refresh}
					/>
					<IconButton
						label="Remove this link"
						icon={<X className={ICON} aria-hidden="true" />}
						onClick={() => attempt(() => api.removeLink(link.id))}
					/>
				</>
			}
		/>
	);
}

// "jane.example · saved 3 days ago", or "jane.example · saving again…" while it is fetched.
function LinkDetail({ link, refreshing }: { link: Link; refreshing: boolean }) {
	if (refreshing) return <span>{host(link.url)} · saving again…</span>;
	return (
		<span>
			{host(link.url)} · saved {ago(link.fetchedAt, Date.now())}
		</span>
	);
}

// A link's page title, or its address when the page has none.
function linkName(link: Link): string {
	if (link.title !== null) return link.title;
	return link.url;
}

// "https://www.jane.example/about" -> "jane.example".
function host(url: string): string {
	if (!URL.canParse(url)) return url;
	return new URL(url).hostname.replace(/^www\./, "");
}

// The field for a new link. Adding fetches the page first, so the button says so meanwhile; a
// page Xsocial cannot read stays in the field, with a toast saying why.
function AddLink() {
	const [url, setUrl] = useState("");
	const [adding, setAdding] = useState(false);

	async function submit(event: FormEvent) {
		event.preventDefault();
		setAdding(true);
		if (await attempt(() => api.addLink(url))) setUrl("");
		setAdding(false);
	}

	return (
		<form onSubmit={submit} className="flex gap-3">
			<input
				aria-label="A link about you"
				type="text"
				inputMode="url"
				autoComplete="off"
				value={url}
				onChange={(event) => setUrl(event.currentTarget.value)}
				placeholder="https://jane.example/about"
				className="h-8 min-w-0 flex-1 rounded-sm border border-hairline bg-canvas-elevated px-3 text-body-md text-ink placeholder:text-faint"
			/>
			<Button variant="ghost" type="submit" disabled={url.trim() === "" || adding}>
				<AddLabel adding={adding} />
			</Button>
		</form>
	);
}

function AddLabel({ adding }: { adding: boolean }) {
	if (adding) return "Saving…";
	return "Add link";
}
