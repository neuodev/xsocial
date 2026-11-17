import {
	type CompanyId,
	type LeadId,
	type SubjectTag,
	type SubjectTagId,
	SubjectTagIdSchema,
} from "@xsocial/common";
import { type Choice, type PropertyLook, PropertySet } from "@xsocial/ui";
import { Tag } from "lucide-react";
import { startTransition, useOptimistic } from "react";

import { api, toastFailure } from "@/api";
import { useCommand } from "@/hooks/command";

/** What is tagged: a lead with the lead tags, or a company with the company tags. */
export type Tagged = { subject: "lead"; id: LeadId } | { subject: "company"; id: CompanyId };

/**
 * A lead's or a company's tags, picked from Linear's menu (@xsocial/ui's `PropertySet`), any
 * number, in a page's properties (`row`): the company page's, a lead's profile. The set's tags
 * are the org's, made in Settings › AI with what each means (settings/tags.tsx), so none is made
 * from what is typed here.
 *
 *   Tags   🏷 Decision maker, Champion
 *   ┌──────────────────────────────┐
 *   │ Tag…                         │
 *   │ •  Champion               ✓  │
 *   │ •  Decision maker         ✓  │
 *   │ •  Gatekeeper                │
 *   └──────────────────────────────┘
 *
 * Every pick is optimistic: it shows at once, the tags are set, and it holds until the page
 * loads again (`reload`); a refusal toasts, and the reload puts back what is true.
 */
export function TagsPicker({
	tagged,
	tagIds,
	reload,
	look = "row",
}: {
	/** The lead or company tagged. */
	tagged: Tagged;
	/** The tags it has now. */
	tagIds: SubjectTagId[];
	/** Reads the page again, settling once it has: what a pick holds out for. */
	reload: () => Promise<void>;
	/** How the trigger looks; a page's row by default. */
	look?: PropertyLook;
}) {
	const [tags] = useCommand(() => api.subjectTags(tagged.subject), tagged.subject, {
		topics: ["tags"],
	});
	const [shown, setShown] = useOptimistic(tagIds);
	const set = tags.state === "ready" ? tags.data : [];

	/** Shows the tags picked at once, sets them, then holds until the page has them. */
	function pick(picked: string[]) {
		const next = picked.map((id) => SubjectTagIdSchema.parse(id));
		startTransition(async () => {
			setShown(next);
			await toastFailure(tag(tagged, next));
			await reload();
		});
	}

	const choices: Choice[] = set.map((each) => ({
		value: each.id,
		label: each.name,
		icon: <Dot />,
	}));
	return (
		<PropertySet
			aria-label="Tags"
			placeholder="Tag…"
			look={look}
			choices={choices}
			values={shown}
			onChange={pick}
			trigger={<Named has={set.filter((each) => shown.includes(each.id))} />}
		/>
	);
}

/** Sets the lead's or the company's tags to exactly `tagIds`. */
function tag(tagged: Tagged, tagIds: SubjectTagId[]): Promise<unknown> {
	if (tagged.subject === "lead") return api.tagLead({ id: tagged.id, tagIds });
	return api.tagCompany({ id: tagged.id, tagIds });
}

/** A tag's mark in the menu: a grey dot. */
function Dot() {
	return <span aria-hidden="true" className="size-2 rounded-full bg-mute" />;
}

/** The trigger: the tags' names, or "Add tags" in grey while it has none. */
function Named({ has }: { has: SubjectTag[] }) {
	const icon = <Tag className="size-3.5 shrink-0 text-body" aria-hidden="true" />;
	if (has.length === 0) {
		return (
			<>
				{icon}
				<span className="text-mute">Add tags</span>
			</>
		);
	}
	return (
		<>
			{icon}
			<span className="truncate">{has.map((each) => each.name).join(", ")}</span>
		</>
	);
}
