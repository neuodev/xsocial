import type { SubjectTag, SubjectTagId } from "@xsocial/common";
import type { ReactNode } from "react";
import { isDefined } from "remeda";

import type { Loaded } from "@/hooks/command";

/** The most tags a row shows before "+2". */
const SHOWN_TAGS = 2;

/** A set's tags by id once loaded, to name a row's; none meanwhile. */
export function tagByIdOf(tags: Loaded<SubjectTag[]>): Map<SubjectTagId, SubjectTag> {
	if (tags.state !== "ready") return new Map();
	return new Map(tags.data.map((tag) => [tag.id, tag]));
}

/**
 * A row's tags, as Linear's hairline pills with their dot, the first two and how many more; a tag
 * removed meanwhile is left out. `icon` takes the dot's place, to tell a set apart.
 *
 *   4 tags → 4 − 2 = 2 more: (• Customer) (• Hiring) +2
 */
export function Tags({
	ids,
	tagById,
	icon,
}: {
	ids: readonly SubjectTagId[];
	tagById: ReadonlyMap<SubjectTagId, SubjectTag>;
	icon?: ReactNode;
}) {
	const tags = ids.map((id) => tagById.get(id)).filter(isDefined);
	if (tags.length === 0) return null;
	return (
		<span className="flex shrink-0 items-center gap-1">
			{tags.slice(0, SHOWN_TAGS).map((tag) => (
				<TagPill key={tag.id} name={tag.name} icon={icon} />
			))}
			<MoreTags count={tags.length - SHOWN_TAGS} />
		</span>
	);
}

/** One tag, a hairline pill with its dot: "(• Customer)", a long name cut short with "…". */
function TagPill({ name, icon }: { name: string; icon: ReactNode }) {
	return (
		<span className="flex h-6 max-w-32 items-center gap-1.5 rounded-full border border-hairline px-2 text-body-sm text-body">
			<Mark icon={icon} />
			<span dir="auto" className="truncate">
				{name}
			</span>
		</span>
	);
}

/** A pill's mark: the icon given, else the dot. */
function Mark({ icon }: { icon: ReactNode }) {
	if (icon === undefined) {
		return <span aria-hidden="true" className="size-2 shrink-0 rounded-full bg-mute" />;
	}
	return (
		<span aria-hidden="true" className="flex shrink-0 text-mute [&_svg]:size-3">
			{icon}
		</span>
	);
}

/** How many tags the row leaves out, "+2"; nothing when it shows them all. */
function MoreTags({ count }: { count: number }) {
	if (count <= 0) return null;
	return <span className="text-body-sm text-mute">+{count}</span>;
}
