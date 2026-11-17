import type { AssetId } from "@xsocial/common";
import { Skeleton, Unavailable, VideoPlayer } from "@xsocial/ui";
import type { ComponentProps } from "react";

import { type AssetLink, api } from "@/api";
import { type Loaded, useCommand } from "@/hooks/command";

/** How the player sits: in its own frame, or filling a cell like an image (`VideoPlayer`'s). */
type Look = ComponentProps<typeof VideoPlayer>["look"];

/**
 * A video of the library in our player, streamed from its signed link as a browser streams any
 * video, asking the parts it needs as it plays and seeks. Its shape while the link loads; failed,
 * why, with "Try again". `className` sizes it: "aspect-[4/5] w-full", "size-full p-6".
 */
export function AssetVideo({
	assetId,
	label,
	className,
	look,
}: {
	assetId: AssetId;
	/** What the video is, for screen readers: its file's name. */
	label: string;
	className: string;
	look?: Look;
}) {
	// A link changes with no data, so no change reloads it; a new one comes with the next visit.
	const [link] = useCommand(() => api.assetLink(assetId), assetId, { topics: [] });
	return (
		<div className={className}>
			<Playing link={link} label={label} look={look} />
		</div>
	);
}

function Playing({ link, label, look }: { link: Loaded<AssetLink>; label: string; look: Look }) {
	if (link.state === "loading") {
		return <Skeleton className="size-full" label={`Loading ${label}`} />;
	}
	if (link.state === "failed") return <Unavailable what={label} />;
	return <VideoPlayer src={link.data.url} label={label} look={look} />;
}
