import { type Asset, api, assetUrl, type Medium } from "@/api";
import type { Shown } from "@/components/content/drafts/preview";
import type { Draft } from "@/components/content/drafts/saving";
import { type Loaded, useCommand } from "@/hooks/command";

// The files a draft's preview shows, in order: those Publora has (a saved draft's), then those
// waiting to go in (a new one's), each read from the library; those still loading, or gone from
// it, left out.
export function useShown(draft: Draft): Shown[] {
	const [waitingAssets] = useCommand(
		() => Promise.all(draft.waiting.map((id) => api.asset(id))),
		draft.waiting.join(","),
		{ topics: ["assets"] },
	);
	return [...savedOf(draft), ...waitingOf(waitingAssets)];
}

function savedOf(draft: Draft): Shown[] {
	if (draft.saved === null) return [];
	return draft.saved.media.map(shownOfMedium);
}

function waitingOf(waiting: Loaded<(Asset | null)[]>): Shown[] {
	if (waiting.state !== "ready") return [];
	return waiting.data.flatMap((asset) => (asset === null ? [] : [shownOfAsset(asset)]));
}

// A file in Publora as a preview shows it: an image from the library by its picture.
//
// | medium                          | shown                                 |
// | ------------------------------- | ------------------------------------- |
// | image, from the library's a1    | image, xsocial://a1                   |
// | document "deck.pdf"             | document, no picture, "deck.pdf"      |
// | image put in on Publora's app   | image, no picture (a tile)            |
export function shownOfMedium(medium: Medium): Shown {
	const kind = medium.kind === null ? "file" : medium.kind;
	const url = kind === "image" && medium.assetId !== null ? assetUrl(medium.assetId) : null;
	return { key: medium.id, kind, url, name: nameOf(medium.name) };
}

// A file of the library waiting to go in, as a preview shows it: a PDF as a document.
export function shownOfAsset(asset: Asset): Shown {
	if (asset.kind === "image") {
		return { key: asset.id, kind: "image", url: assetUrl(asset.id), name: asset.name };
	}
	if (asset.kind === "video") return { key: asset.id, kind: "video", url: null, name: asset.name };
	const kind = asset.mime === "application/pdf" ? "document" : "file";
	return { key: asset.id, kind, url: null, name: asset.name };
}

function nameOf(name: string | null): string {
	if (name === null) return "A file";
	return name;
}
