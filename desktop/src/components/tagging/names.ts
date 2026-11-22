import type { SubjectTag, SubjectTagId } from "@xsocial/common";

import type { Loaded } from "@/hooks/command";

/**
 * The names of the tags a lead or company has (`ids`), as its row shows them (@xsocial/ui's
 * `TagPills`), in the order the org added them; none while the org's tags load or failed to,
 * and none for a tag removed meanwhile.
 *
 *   ids [hiring, customer], tags Customer, Hiring, Partner → ["Customer", "Hiring"]
 */
export function tagNames(ids: readonly SubjectTagId[], tags: Loaded<SubjectTag[]>): string[] {
	if (tags.state !== "ready") return [];
	return tags.data.filter((tag) => ids.includes(tag.id)).map((tag) => tag.name);
}
