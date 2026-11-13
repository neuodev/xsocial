import { Briefcase, FileText, Link as LinkIcon, Play } from "lucide-react";
import { useState } from "react";

import type { MediaCard, Media as MediaData, MediaImage } from "@/api";
import { api, toastFailure } from "@/api";

// How many pictures the grid shows; past them, the last tile says how many more there are.
const SHOWN = 4;

const CARD_ICONS = { article: LinkIcon, job: Briefcase, document: FileText };

// What a post shows besides its text, under it as on LinkedIn: its pictures, then the card of
// what it links to. Shown whole, a click opening the post itself (`onOpen`), where the rest is.
//
//   one picture         two or more, the first four    a card
//   ┌──────────────┐    ┌──────┬──────┐                ┌────┬───────────────────────┐
//   │              │    │      │      │                │logo│ Devops Engineer       │
//   │              │    ├──────┼──────┤                │    │ Job by eyouth · Cairo │
//   └──────────────┘    │      │  +3  │                └────┴───────────────────────┘
//                       └──────┴──────┘
export function Media({ media, onOpen }: { media: MediaData; onOpen: () => void }) {
	return (
		<>
			<Pictures images={media.images} onOpen={onOpen} />
			<Card card={media.card} />
		</>
	);
}

// The pictures: one at its own shape, up to a height; several as square tiles, two a row.
function Pictures({ images, onOpen }: { images: MediaImage[]; onOpen: () => void }) {
	const [first] = images;
	if (first === undefined) return null;
	if (images.length === 1) {
		return (
			<button
				type="button"
				title="Open the post on LinkedIn"
				className="mt-3 block w-full cursor-pointer overflow-hidden rounded-sm border border-hairline bg-hairline-soft"
				onClick={onOpen}
			>
				<Picture image={first} className="max-h-72 w-full object-cover" />
			</button>
		);
	}
	const more = images.length - SHOWN;
	return (
		<button
			type="button"
			title="Open the post on LinkedIn"
			className="mt-3 grid w-full cursor-pointer grid-cols-2 gap-1 overflow-hidden rounded-sm border border-hairline"
			onClick={onOpen}
		>
			{images.slice(0, SHOWN).map((image, index) => (
				<Tile key={image.url} image={image} more={index === SHOWN - 1 ? more : 0} />
			))}
		</button>
	);
}

// A square tile of the grid; the last one shown says "+3" over it when more are left out.
function Tile({ image, more }: { image: MediaImage; more: number }) {
	return (
		<span className="relative block aspect-square bg-hairline-soft">
			<Picture image={image} className="size-full object-cover" />
			<More count={more} />
		</span>
	);
}

function More({ count }: { count: number }) {
	if (count <= 0) return null;
	return (
		<span className="absolute inset-0 flex items-center justify-center bg-scrim text-heading-md text-white">
			+{count}
		</span>
	);
}

// One picture, with a play mark over a video's cover, both on the fixed dark scrim so they read
// over any photo in either theme. Decorative to screen readers, which get the post's text
// instead (LinkedIn gives no description of an image). A picture that fails to load hides,
// leaving its tile's grey. No referrer is sent, as for avatars.
function Picture({ image, className }: { image: MediaImage; className: string }) {
	const [failed, setFailed] = useState(false);
	if (failed) return null;
	return (
		<span className="relative block size-full">
			<img
				src={image.url}
				alt=""
				loading="lazy"
				referrerPolicy="no-referrer"
				onError={() => setFailed(true)}
				className={className}
			/>
			<VideoMark image={image} />
		</span>
	);
}

function VideoMark({ image }: { image: MediaImage }) {
	if (image.kind !== "video") return null;
	return (
		<span className="absolute inset-0 flex items-center justify-center">
			<span className="flex size-12 items-center justify-center rounded-full bg-scrim text-white">
				<Play aria-hidden="true" className="size-5" />
			</span>
		</span>
	);
}

// The card of an article, a job or a document: its picture (or its kind's icon), title and
// subtitle. It opens what it links to; a document's card only names it.
function Card({ card }: { card: MediaCard | null }) {
	if (card === null) return null;
	const { url } = card;
	if (url === null) {
		return (
			<div className="mt-3 rounded-sm border border-hairline p-3">
				<CardContent card={card} />
			</div>
		);
	}
	return (
		<button
			type="button"
			title="Open it in the browser"
			className="mt-3 block w-full cursor-pointer rounded-sm border border-hairline p-3 text-start hover:bg-hairline-soft"
			onClick={() => toastFailure(api.openLink(url))}
		>
			<CardContent card={card} />
		</button>
	);
}

function CardContent({ card }: { card: MediaCard }) {
	return (
		<span className="flex items-center gap-3">
			<CardPicture card={card} />
			<span className="min-w-0">
				<span dir="auto" className="line-clamp-2 block text-label-sm text-ink">
					{card.title}
				</span>
				<CardSubtitle subtitle={card.subtitle} />
			</span>
		</span>
	);
}

function CardSubtitle({ subtitle }: { subtitle: string | null }) {
	if (subtitle === null) return null;
	return (
		<span dir="auto" className="block truncate text-body-sm text-mute">
			{subtitle}
		</span>
	);
}

// The card's picture, or its kind's icon on grey when it has none or it fails to load.
function CardPicture({ card }: { card: MediaCard }) {
	const [failed, setFailed] = useState(false);
	if (card.image === null || failed) {
		const Icon = CARD_ICONS[card.kind];
		return (
			<span className="flex size-12 shrink-0 items-center justify-center rounded-sm bg-hairline-soft text-mute">
				<Icon aria-hidden="true" className="size-5" />
			</span>
		);
	}
	return (
		<img
			src={card.image}
			alt=""
			referrerPolicy="no-referrer"
			onError={() => setFailed(true)}
			className="size-12 shrink-0 rounded-sm border border-hairline bg-hairline-soft object-cover"
		/>
	);
}
