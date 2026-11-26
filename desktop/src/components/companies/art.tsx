import { Tile } from "@/components/content/art";

/**
 * The Companies screen's empty state's art: the tile (content/art.tsx) with a building, centred
 * on (70, 60), every corner rounded as the tile's are: its outline in ink, 28 × 36 from (56, 42),
 * its corners 5 round; two rows of windows in grey; and its door in the middle of its foot, its
 * top corners 2 round.
 *
 *   ╭───────╮
 *   │ ▫   ▫ │   windows: x 62 to 64 and 76 to 78, at y 50 and 59
 *   │ ▫   ▫ │
 *   │  ╭─╮  │   door: x 67 to 73, from y 70 down
 *   ╰──┴─┴──╯
 */
export function BuildingArt() {
	return (
		<Tile>
			<rect x="56" y="42" width="28" height="36" rx="5" className="stroke-ink" />
			<path d="M62,50 L64,50 M76,50 L78,50 M62,59 L64,59 M76,59 L78,59" className="stroke-mute" />
			<path
				d="M67,78 L67,72 A2,2 0 0 1 69,70 L71,70 A2,2 0 0 1 73,72 L73,78"
				className="stroke-body"
			/>
		</Tile>
	);
}
