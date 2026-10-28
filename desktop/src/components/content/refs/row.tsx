import { LinkedinIcon } from "@xsocial/ui";
import { FileText, Film, ImageIcon, Link2, NotebookPen, Quote } from "lucide-react";
import { useState } from "react";

import { assetUrl, type Ref } from "@/api";
import { Viewers } from "@/components/common/viewers";
import { TagLabel } from "@/components/content/tags";
import { shortDate } from "@/format";

// One ref in the list, Linear-style: one dense line across the panel, opened in its side peek
// with a click.
//
//   in  Jane Doe  One thing product marketing keeps…   (Hiring) ✎      LinkedIn   Oct 22
//   🔗  Hiring at Acme  How we hire, and why…                           acme.com   Oct 20
//   ❝   Hire slowly, fire fast.                         (Quotes)                   Oct 17
//   ▣   Stripe's pricing page                                      Stripe's blog   Oct 24
//   📄  deck.pdf                                                                   Oct 24
//
// Its kind's icon (an image file's own picture, small), its title (a post's author, a link's
// title, a text's words, a file's title, else its name) then the rest in grey (a post's words,
// a link's description), its tags, a pencil when it has a note, where it is from, and the day
// it was saved.
export function RefRow({ saved, onOpen }: { saved: Ref; onOpen: () => void }) {
	return (
		<li>
			<button
				type="button"
				onClick={onOpen}
				className="flex h-11 w-full cursor-pointer items-center gap-3 px-6 text-start text-body-md transition-colors hover:bg-hairline-soft focus-visible:bg-hairline-soft focus-visible:outline-none"
			>
				<KindIcon saved={saved} />
				<span className="flex min-w-0 flex-1 items-baseline gap-2">
					<span dir="auto" className="max-w-[60%] shrink-0 truncate text-ink">
						{titleOf(saved)}
					</span>
					<span dir="auto" className="min-w-0 truncate text-mute">
						{restOf(saved)}
					</span>
				</span>
				<span className="flex shrink-0 items-center gap-1.5">
					<Viewers item={{ kind: "ref", id: saved.id }} size="xs" />
					{saved.tags.map((tag) => (
						<TagLabel key={tag.id} tag={tag} />
					))}
					<Noted saved={saved} />
				</span>
				<span dir="auto" className="w-32 shrink-0 truncate text-end text-body-sm text-mute">
					{fromOf(saved)}
				</span>
				<span className="w-14 shrink-0 text-end text-body-sm text-faint tabular-nums">
					{shortDate(saved.createdAt)}
				</span>
			</button>
		</li>
	);
}

function KindIcon({ saved }: { saved: Ref }) {
	if (saved.kind === "linkedin-post") {
		return <LinkedinIcon className="size-4 shrink-0 text-mute" />;
	}
	if (saved.kind === "link")
		return <Link2 aria-hidden="true" className="size-4 shrink-0 text-mute" />;
	if (saved.kind === "file") return <FileIcon saved={saved} />;
	return <Quote aria-hidden="true" className="size-4 shrink-0 text-mute" />;
}

// A file ref's icon: an image's own picture, small; a video's or any other file's icon.
function FileIcon({ saved }: { saved: Ref }) {
	if (saved.file?.kind === "image") return <Thumbnail saved={saved} />;
	return <FileKindIcon mime={mimeOf(saved)} className="size-4 shrink-0 text-mute" />;
}

// A file ref's type; "" while the library's file is unknown (removed meanwhile).
function mimeOf(saved: Ref): string {
	if (saved.file === null) return "";
	return saved.file.mime;
}

// The icon of a file of type `mime`: an image, a video, or any other file (a PDF, a deck).
//
// | mime              | icon      |
// | ----------------- | --------- |
// | image/png         | image     |
// | video/mp4         | film      |
// | application/pdf   | file text |
export function FileKindIcon({ mime, className }: { mime: string; className: string }) {
	if (mime.startsWith("image/")) return <ImageIcon aria-hidden="true" className={className} />;
	if (mime.startsWith("video/")) return <Film aria-hidden="true" className={className} />;
	return <FileText aria-hidden="true" className={className} />;
}

// An image file's picture, as small as the other kinds' icons, cropped square, described by what
// the user said it is (`altOf`); the image icon when it can't be shown (its file gone from the
// library, or not loaded).
function Thumbnail({ saved }: { saved: Ref }) {
	const [broken, setBroken] = useState(false);
	if (saved.assetId === null || broken) {
		return <ImageIcon aria-hidden="true" className="size-4 shrink-0 text-mute" />;
	}
	return (
		<img
			src={assetUrl(saved.assetId)}
			alt={altOf(saved)}
			onError={() => setBroken(true)}
			className="size-5 shrink-0 rounded-sm border border-hairline object-cover"
		/>
	);
}

// A pencil, once a ref has a note.
function Noted({ saved }: { saved: Ref }) {
	if (saved.note === null) return null;
	return (
		<NotebookPen aria-label="Has a note" role="img" className="size-3.5 shrink-0 text-faint" />
	);
}

// What a ref is called in the list: a post's author, a link's title (else its address), a
// text's words, a file's title (else its name).
//
// | ref                                   | title              |
// | ------------------------------------- | ------------------ |
// | a post by Jane Doe                    | Jane Doe           |
// | a post by no one named                | A LinkedIn post    |
// | a link titled "Hiring at Acme"        | Hiring at Acme     |
// | a link with no title                  | https://acme.com/a |
// | a text "Hire slowly, fire fast."      | Hire slowly, fire fast. |
// | a file titled "Stripe's pricing"      | Stripe's pricing   |
// | a file deck.pdf with no title yet     | deck.pdf           |
export function titleOf(saved: Ref): string {
	if (saved.kind === "linkedin-post") return firstOf(saved.author.name, "A LinkedIn post");
	if (saved.kind === "link") return firstOf(saved.title, firstOf(saved.url, "A web page"));
	if (saved.kind === "file") return firstOf(saved.title, nameOf(saved));
	return firstOf(saved.text, "A text");
}

// A file ref's file's name: "deck.pdf"; "A file" while the library's file is unknown.
function nameOf(saved: Ref): string {
	if (saved.file === null) return "A file";
	return saved.file.name;
}

// What an image file's picture shows, for those who can't see it: what the user said it is, and
// where it comes from when they said that too; "An image" until they say anything.
//
// | title                   | source          | alt                                     |
// | ----------------------- | --------------- | --------------------------------------- |
// | "Stripe's pricing page" | "Stripe's blog" | "Stripe's pricing page, from Stripe's blog" |
// | "Stripe's pricing page" | none            | "Stripe's pricing page"                 |
// | none                    | "Stripe's blog" | "An image from Stripe's blog"           |
// | none                    | none            | "An image"                              |
export function altOf(saved: Ref): string {
	const what = firstOf(saved.title, "An image");
	if (saved.source === null) return what;
	if (saved.title === null) return `${what} from ${saved.source}`;
	return `${what}, from ${saved.source}`;
}

// What follows the title, in grey: a post's words, a link's description; nothing for a text,
// whose words are its title, or a file, which has none. On one line.
export function restOf(saved: Ref): string {
	if (saved.kind === "text" || saved.text === null) return "";
	return saved.text.replace(/\s+/g, " ").trim();
}

// Where a ref is from: LinkedIn for a post, a link's site, a file's source; else the host of its
// address (a link's, a text's source, the page a file goes with); nothing for none.
//
// | ref                                         | from          |
// | ------------------------------------------- | ------------- |
// | a link of the site "Acme"                   | Acme          |
// | a file from "Stripe's blog"                 | Stripe's blog |
// | a file of https://stripe.com/pricing only   | stripe.com    |
// | a text with no source                       | (nothing)     |
export function fromOf(saved: Ref): string {
	if (saved.kind === "linkedin-post") return "LinkedIn";
	if (saved.kind === "link" && saved.site !== null) return saved.site;
	if (saved.kind === "file" && saved.source !== null) return saved.source;
	if (saved.url === null) return "";
	return hostOf(saved.url);
}

// An address's host, without "www.": "https://www.acme.com/a" → "acme.com"; the address itself
// when it can't be read.
export function hostOf(url: string): string {
	if (!URL.canParse(url)) return url;
	return new URL(url).host.replace(/^www\./, "");
}

// `text`, or `otherwise` when there is none.
function firstOf(text: string | null, otherwise: string): string {
	if (text === null) return otherwise;
	return text;
}
