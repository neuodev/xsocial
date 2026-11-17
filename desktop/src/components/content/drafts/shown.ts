import { type Asset, api, type Medium } from "@/api";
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

// A file in Publora as a preview shows it, by the library's asset it is.
//
// | medium                          | shown                                 |
// | ------------------------------- | ------------------------------------- |
// | video, from the library's a1    | video, asset a1                       |
// | document "deck.pdf"             | document, "deck.pdf"                  |
// | image put in on Publora's app   | image, no asset (a tile)              |
export function shownOfMedium(medium: Medium): Shown {
	const kind = medium.kind === null ? "file" : medium.kind;
	return { key: medium.id, kind, assetId: medium.assetId, name: nameOf(medium.name) };
}

// A file of the library waiting to go in, as a preview shows it: a PDF as a document.
export function shownOfAsset(asset: Asset): Shown {
	return { key: asset.id, kind: kindOf(asset), assetId: asset.id, name: asset.name };
}

// An asset's kind as a preview shows it: "deck.pdf" → document, "notes.zip" → file.
function kindOf(asset: Asset): Shown["kind"] {
	if (asset.kind !== "file") return asset.kind;
	if (asset.mime === "application/pdf") return "document";
	return "file";
}

function nameOf(name: string | null): string {
	if (name === null) return "A file";
	return name;
}
