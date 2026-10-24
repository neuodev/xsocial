import { LinkedinIcon } from "@xsocial/ui";
import { Link2, NotebookPen, Quote } from "lucide-react";

import type { Ref } from "@/api";
import { TagLabel } from "@/components/content/tags";
import { ago } from "@/format";

// One ref in the list, Linear-style: one dense line, opened in its side peek with a click.
//
//   in  Jane Doe  One thing product marketing keeps…   (Hiring) ✎   LinkedIn   2 days ago
//   🔗  Hiring at Acme  How we hire, and why…                        acme.com   5 days ago
//   ❝   Hire slowly, fire fast.                         (Quotes)              1 week ago
//
// Its kind's icon, its title (a post's author, a link's title, a text's words) then the rest in
// grey (a post's words, a link's description), its tags, a pencil when it has a note, where it
// is from, and when it was saved.
export function RefRow({ saved, now, onOpen }: { saved: Ref; now: number; onOpen: () => void }) {
	return (
		<li>
			<button
				type="button"
				onClick={onOpen}
				className="flex h-11 w-full cursor-pointer items-center gap-3 px-3 text-start text-body-md transition-colors hover:bg-hairline-soft focus-visible:bg-hairline-soft focus-visible:outline-none"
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
					{saved.tags.map((tag) => (
						<TagLabel key={tag.id} tag={tag} />
					))}
					<Noted saved={saved} />
				</span>
				<span className="w-24 shrink-0 truncate text-end text-body-sm text-mute">
					{fromOf(saved)}
				</span>
				<span className="w-24 shrink-0 text-end text-body-sm text-faint tabular-nums">
					{ago(saved.createdAt, now)}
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
	return <Quote aria-hidden="true" className="size-4 shrink-0 text-mute" />;
}

// A pencil, once a ref has a note.
function Noted({ saved }: { saved: Ref }) {
	if (saved.note === null) return null;
	return (
		<NotebookPen aria-label="Has a note" role="img" className="size-3.5 shrink-0 text-faint" />
	);
}

// What a ref is called in the list: a post's author, a link's title (else its address), a
// text's words.
//
// | ref                                   | title              |
// | ------------------------------------- | ------------------ |
// | a post by Jane Doe                    | Jane Doe           |
// | a post by no one named                | A LinkedIn post    |
// | a link titled "Hiring at Acme"        | Hiring at Acme     |
// | a link with no title                  | https://acme.com/a |
// | a text "Hire slowly, fire fast."      | Hire slowly, fire fast. |
export function titleOf(saved: Ref): string {
	if (saved.kind === "linkedin-post") return firstOf(saved.author.name, "A LinkedIn post");
	if (saved.kind === "link") return firstOf(saved.title, firstOf(saved.url, "A web page"));
	return firstOf(saved.text, "A text");
}

// What follows the title, in grey: a post's words, a link's description; nothing for a text,
// whose words are its title. On one line.
export function restOf(saved: Ref): string {
	if (saved.kind === "text" || saved.text === null) return "";
	return saved.text.replace(/\s+/g, " ").trim();
}

// Where a ref is from: LinkedIn for a post, a link's site, a text's source's host; nothing for a
// text with no source.
export function fromOf(saved: Ref): string {
	if (saved.kind === "linkedin-post") return "LinkedIn";
	if (saved.kind === "link" && saved.site !== null) return saved.site;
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
