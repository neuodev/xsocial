import type { Subject, SubjectTag } from "@xsocial/common";
import { type Choice, type PropertyLook, PropertySet } from "@xsocial/ui";
import { Tag } from "lucide-react";
import { startTransition, useOptimistic } from "react";

import { api, attempt } from "@/api";
import { useCommand } from "@/hooks/command";

// A lead's or a company's tags, picked from Linear's menu (@xsocial/ui's `PropertySet`), any
// number, in a page's properties (`row`): the company page's, a lead's profile. The set's tags
// are the org's, made in Settings › AI with what each means (settings/tags.tsx), so none is made
// from what is typed here.
//
//   Tags   🏷 Decision maker, Champion
//   ┌──────────────────────────────┐
//   │ Tag…                         │
//   │ •  Champion               ✓  │
//   │ •  Decision maker         ✓  │
//   │ •  Gatekeeper                │
//   └──────────────────────────────┘
//
// Every pick is optimistic: it shows at once, the tags are set, and it holds until the page
// loads again (`reload`); a refusal toasts, and the reload puts back what is true.
export function TagsPicker({
	subject,
	id,
	tagIds,
	reload,
	look = "row",
}: {
	subject: Subject;
	// The lead's or the company's id.
	id: string;
	tagIds: string[];
	reload: () => Promise<void>;
	look?: PropertyLook;
}) {
	const [tags] = useCommand(() => api.subjectTags(subject), subject);
	const [shown, setShown] = useOptimistic(tagIds);
	const set = tags.state === "ready" ? tags.data : [];

	function pick(next: string[]) {
		startTransition(async () => {
			setShown(next);
			await attempt(() => tagged(subject, id, next));
			await reload();
		});
	}

	const choices: Choice[] = set.map((tag) => ({ value: tag.id, label: tag.name, icon: <Dot /> }));
	return (
		<PropertySet
			aria-label="Tags"
			placeholder="Tag…"
			look={look}
			choices={choices}
			values={shown}
			onChange={pick}
			trigger={<Named has={set.filter((tag) => shown.includes(tag.id))} />}
		/>
	);
}

// Sets the lead's or the company's tags to exactly `tagIds`.
function tagged(subject: Subject, id: string, tagIds: string[]): Promise<unknown> {
	if (subject === "lead") return api.tagLead({ id, tagIds });
	return api.tagCompany({ id, tagIds });
}

function Dot() {
	return <span aria-hidden="true" className="size-2 rounded-full bg-mute" />;
}

// The trigger: the tags' names, or "Add tags" in grey while it has none.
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
			<span className="truncate">{has.map((tag) => tag.name).join(", ")}</span>
		</>
	);
}
