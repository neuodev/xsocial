import { Editable, GrowingText, IconButton, Popover } from "@xsocial/ui";
import { Check, Pencil, Plus, Tag, Trash2 } from "lucide-react";
import { useState } from "react";

import { api, attempt, type ContentTag } from "@/api";
import { creatable, matching, toggled } from "@/components/content/board";

// The org's content tags, shared by its ideas and refs (and in time its assets and posts), apart
// from the activity tags of Settings: shown on a card (`TagLabel`), and picked, created, renamed
// and removed from the card's tag button (`TagMenu`), Linear-style.

// A tag, small, on the hairline grey: "Hiring". A step darker than a hovered card's soft
// grey, so it shows on the card at rest and hovered alike.
export function TagLabel({ tag }: { tag: ContentTag }) {
	return (
		<span dir="auto" className="rounded-full bg-hairline px-2 py-0.5 text-eyebrow text-body">
			{tag.name}
		</span>
	);
}

// The card's tag button, opening a small popover over the org's tags:
//
//   Tag…                       ← type to filter; Enter picks the first row
//   ✓ Hiring             ✎ 🗑  ← click to put on or take off; rename, remove on hover
//     Pricing
//   + Create “Founders”        ← once what is typed names no tag
//
// Each click saves at once (`onTag`, with all the tags it has from then on); Escape or a click
// outside closes it. For anything the org tags: an idea, a ref.
export function TagMenu({
	has,
	tags,
	onTag,
	size = "md",
}: {
	// The tags it has.
	has: ContentTag[];
	// The org's tags.
	tags: ContentTag[];
	// Saves the tags it has from now on, by id.
	onTag: (tagIds: string[]) => Promise<unknown>;
	// Its button's size: `sm` on a card or a page's sidebar, `md` in a side peek's bar (a ref's).
	size?: "sm" | "md";
}) {
	const [open, setOpen] = useState(false);
	return (
		<Popover
			label="Tags"
			icon={<Tag aria-hidden="true" className="size-4" />}
			size={size}
			open={open}
			onOpenChange={setOpen}
		>
			<TagSearch has={has} tags={tags} onTag={onTag} />
		</Popover>
	);
}

function TagSearch({
	has,
	tags,
	onTag,
}: {
	has: ContentTag[];
	tags: ContentTag[];
	onTag: (tagIds: string[]) => Promise<unknown>;
}) {
	const [query, setQuery] = useState("");
	const chosen = has.map((tag) => tag.id);
	const found = matching(tags, query);
	const name = creatable(tags, query);

	const toggle = (id: string) => attempt(() => onTag(toggled(chosen, id)));

	async function create(name: string) {
		const result = await attempt(async () => {
			const tag = await api.addContentTag(name);
			await onTag([...chosen, tag.id]);
		});
		if (result) setQuery("");
	}

	// Enter: the first row, a tag found, else creating what was typed.
	function pickFirst() {
		const first = found.at(0);
		if (first !== undefined) {
			toggle(first.id);
			return;
		}
		if (name !== null) create(name);
	}

	return (
		<div className="flex flex-col">
			<div className="border-hairline border-b px-2 py-1.5">
				<GrowingText
					value={query}
					onChange={setQuery}
					label="Find or create a tag"
					placeholder="Tag…"
					singleLine
					onSubmit={pickFirst}
				/>
			</div>
			<ul className="flex max-h-64 flex-col overflow-y-auto pt-1">
				{found.map((tag) => (
					<TagRow
						key={tag.id}
						tag={tag}
						chosen={chosen.includes(tag.id)}
						onToggle={() => toggle(tag.id)}
					/>
				))}
				<CreateRow name={name} onCreate={create} />
			</ul>
			<NoTags tags={tags} query={query} />
		</div>
	);
}

// One tag: a row to click, with a check while the idea has it; rename and remove show on hover,
// renaming in place.
function TagRow({
	tag,
	chosen,
	onToggle,
}: {
	tag: ContentTag;
	chosen: boolean;
	onToggle: () => void;
}) {
	const [renaming, setRenaming] = useState(false);
	if (renaming) {
		return (
			<li className="rounded-sm px-2 py-1.5 ps-8">
				<Editable
					value={tag.name}
					label="The tag's new name"
					singleLine
					focusOnMount
					save={(name) => attempt(() => api.renameContentTag({ id: tag.id, name }))}
					onDone={() => setRenaming(false)}
				/>
			</li>
		);
	}
	return (
		<li className="group/tag flex items-center rounded-sm hover:bg-hairline-soft">
			<button
				type="button"
				aria-pressed={chosen}
				onClick={onToggle}
				className="flex min-w-0 flex-1 items-center gap-2 px-2 py-1.5 text-start"
			>
				<Checked chosen={chosen} />
				<span dir="auto" className="truncate">
					{tag.name}
				</span>
			</button>
			<div className="flex opacity-0 transition-opacity group-focus-within/tag:opacity-100 group-hover/tag:opacity-100">
				<IconButton
					label={`Rename ${tag.name}`}
					icon={<Pencil aria-hidden="true" className="size-4" />}
					onClick={() => setRenaming(true)}
				/>
				<IconButton
					label={`Remove ${tag.name}`}
					hint="It comes off every idea and ref that has it."
					icon={<Trash2 aria-hidden="true" className="size-4" />}
					onClick={() => attempt(() => api.removeContentTag(tag.id))}
				/>
			</div>
		</li>
	);
}

// The check of a tag the idea has, in a fixed column so names line up either way.
function Checked({ chosen }: { chosen: boolean }) {
	if (!chosen) return <span aria-hidden="true" className="size-4 shrink-0" />;
	return <Check aria-hidden="true" className="size-4 shrink-0 text-link" />;
}

// "Create “Founders”", once what is typed names no tag.
function CreateRow({ name, onCreate }: { name: string | null; onCreate: (name: string) => void }) {
	if (name === null) return null;
	return (
		<li>
			<button
				type="button"
				onClick={() => onCreate(name)}
				className="flex w-full items-center gap-2 rounded-sm px-2 py-1.5 text-start text-body hover:bg-hairline-soft"
			>
				<Plus aria-hidden="true" className="size-4 shrink-0" />
				<span dir="auto" className="truncate">
					Create “{name}”
				</span>
			</button>
		</li>
	);
}

// What to do with no tags yet: type one.
function NoTags({ tags, query }: { tags: ContentTag[]; query: string }) {
	if (tags.length > 0 || query.trim() !== "") return null;
	return <p className="px-2 py-1.5 text-body-sm text-mute">Type a tag's name to create it.</p>;
}
