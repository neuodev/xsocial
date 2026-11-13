import { Tile } from "@/components/content/art";

/**
 * The Companies screen's empty state's art: the tile (content/art.tsx) with a building, centred
 * on (70, 60): its outline in ink, from y 42 to 78; two rows of windows in grey; and its door in
 * the middle of its foot.
 *
 *   ┌───────┐
 *   │ ▫   ▫ │   windows: x 62 to 64 and 76 to 78, at y 50 and 59
 *   │ ▫   ▫ │
 *   │  ▯▯   │   door: x 67 to 73, from y 70 down
 *   └───────┘
 */
export function BuildingArt() {
	return (
		<Tile>
			<path d="M56,78 L56,44 Q56,42 58,42 L82,42 Q84,42 84,44 L84,78 Z" className="stroke-ink" />
			<path d="M62,50 L64,50 M76,50 L78,50 M62,59 L64,59 M76,59 L78,59" className="stroke-mute" />
			<path d="M67,78 L67,70 L73,70 L73,78" className="stroke-body" />
		</Tile>
	);
}
