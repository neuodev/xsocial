import { FileText, Film, Image } from "lucide-react";

import { api, type Medium, type Publication } from "@/api";
import { AskAgent, postReference } from "@/components/content/ask";
import { CHANNEL_TOPICS } from "@/components/content/channels";
import { BoostSection } from "@/components/content/drafts/boost";
import { loadedChannels } from "@/components/content/drafts/channels";
import { titleOf } from "@/components/content/drafts/draft";
import { SentProperties } from "@/components/content/drafts/properties";
import { BarActions } from "@/components/frame";
import { useCommand } from "@/hooks/command";
import { useDetail } from "@/hooks/frame";

// A post that went out (or is going out, or failed), on its page: what it said, read-only, as
// Publora takes no change to it, with its properties beside it, how it did on each channel
// first (properties.tsx, `SentProperties`), and under it its advocates' boost (boost.tsx). It
// opens from Published, or from any list showing a post that has gone out since; its first line
// names it in the bar, "Published" going back.
//
//   ┌──────────────────────────────────────────────────┬───────────────────────────┐
//   │   Hiring is a team sport.                         │ Status    ● Published     │
//   │                                                  │ Went out  2 days ago      │
//   │   And most teams play it alone…                  │ Results                   │
//   │                                                  │ (JM) Jane Mock LinkedIn ↗ │
//   │   ▣ team.png                                     │   1,240 impressions · …   │
//   └──────────────────────────────────────────────────┴───────────────────────────┘
export function Sent({ publication, onBack }: { publication: Publication; onBack: () => void }) {
	const [channels] = useCommand(api.channels, "", { topics: CHANNEL_TOPICS });
	useDetail(titleOf(publication.content), onBack);
	// As tall as the panel at the least, as the writer's page is, so the properties' line runs
	// to its foot however short the post.
	return (
		<div className="flex min-h-full flex-col">
			<BarActions>
				<AskAgent
					hint="Ask how it did and why, or what to post next in its line."
					draft="How did this post do, and why? "
					about={postReference(publication)}
				/>
			</BarActions>
			<div className="flex flex-1">
				<article className="min-w-0 flex-1 px-10 py-12">
					<div className="mx-auto flex w-full max-w-2xl flex-col gap-6">
						<p dir="auto" className="whitespace-pre-wrap text-body-lg text-ink">
							{publication.content}
						</p>
						<Media media={publication.media} />
						<BoostSection publication={publication.id} channels={loadedChannels(channels)} />
					</div>
				</article>
				<SentProperties publication={publication} channels={channels} />
			</div>
		</div>
	);
}

// The files it went out with, each by its kind's icon and its name; nothing for none.
//
//   ▣ team.png    ▶ launch.mp4    ▤ deck.pdf
function Media({ media }: { media: Medium[] }) {
	if (media.length === 0) return null;
	return (
		<ul aria-label="Its files" className="flex flex-wrap gap-2">
			{media.map((medium) => (
				<MediumChip key={medium.id} medium={medium} />
			))}
		</ul>
	);
}

function MediumChip({ medium }: { medium: Medium }) {
	return (
		<li className="flex h-7 items-center gap-1.5 rounded-sm border border-hairline px-2 text-body-sm text-body">
			<KindIcon kind={medium.kind} />
			<span className="max-w-48 truncate">{nameOf(medium)}</span>
		</li>
	);
}

// An image's, a video's, or any other file's icon.
function KindIcon({ kind }: { kind: Medium["kind"] }) {
	if (kind === "image") return <Image aria-hidden="true" className="size-3.5 text-mute" />;
	if (kind === "video") return <Film aria-hidden="true" className="size-3.5 text-mute" />;
	return <FileText aria-hidden="true" className="size-3.5 text-mute" />;
}

// A file's name, or "A file" for one Publora kept none of (put in on its app).
function nameOf(medium: Medium): string {
	if (medium.name === null) return "A file";
	return medium.name;
}
