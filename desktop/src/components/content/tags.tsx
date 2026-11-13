import { type ContentTagId, ContentTagIdSchema } from "@xsocial/common";
import { Editable, GrowingText, IconButton, Popover } from "@xsocial/ui";
import { Check, Pencil, Plus, Tag, Trash2 } from "lucide-react";
import { useState } from "react";

import { api, type ContentTag, toastFailure } from "@/api";
import { creatable, matching, toggled } from "@/components/content/board";
import { useHeld } from "@/hooks/optimistic/held";

/**
 * The org's content tags, shared by its ideas and refs (and in time its assets and posts), apart
 * from the activity tags of Settings: shown on a card (`TagLabel`), and picked, created, renamed
 * and removed from the card's tag button (`TagMenu`), Linear-style.
 */

/**
 * A tag, small, on the hairline grey: "Hiring". A step darker than a hovered card's soft
 * grey, so it shows on the card at rest and hovered alike.
 */
export function TagLabel({ tag }: { tag: ContentTag }) {
	return (
		<span dir="auto" className="rounded-full bg-hairline px-2 py-0.5 text-eyebrow text-body">
			{tag.name}
		</span>
	);
}

/**
 * The card's tag button, opening a small popover over the org's tags:
 *
 *   Tag…                       ← type to filter; Enter picks the first row
 *   ✓ Hiring             ✎ 🗑  ← click to put on or take off; rename, remove on hover
 *     Pricing
 *   + Create “Founders”        ← once what is typed names no tag
 *
 * Each click saves at once (`onTag`, with all the tags it has from then on); Escape or a click
 * outside closes it. For anything the org tags: an idea, a ref.
 */
export function TagMenu({
	has,
	tags,
	onTag,
	size = "md",
}: {
	/** The tags it has. */
	has: ContentTag[];
	/** The org's tags. */
	tags: ContentTag[];
	/** Saves the tags it has from now on, by id. */
	onTag: (tagIds: ContentTagId[]) => Promise<unknown>;
	/** Its button's size: `sm` on a card or a page's sidebar, `md` in a side peek's bar (a ref's). */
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

/**
 * The popover's content: a field finding or naming a tag, the tags it finds, each checked while
 * it is on, and creating one named as typed.
 */
function TagSearch({
	has,
	tags,
	onTag,
}: {
	/** The tags it has. */
	has: ContentTag[];
	/** The org's tags. */
	tags: ContentTag[];
	/** Saves the tags it has from now on, by id. */
	onTag: (tagIds: ContentTagId[]) => Promise<unknown>;
}) {
	const [query, setQuery] = useState("");
	/**
	 * Optimistic (hooks/optimistic/held.ts): the tags checked, and those removed or created, show
	 * so at once, until the screen loads them again; a refusal toasts and puts them back.
	 */
	const [chosen, holdChosen, dropChosen] = useHeld(has.map((tag) => tag.id));
	const [shown, holdTags, dropTags] = useHeld(tags);
	const found = matching(shown, query);
	const name = creatable(shown, query);

	/** Checks or unchecks the tag `id`, at once. */
	async function toggle(id: ContentTagId) {
		const next = toggled(chosen, id);
		holdChosen(next);
		const tagged = await toastFailure(onTag(next));
		if (!tagged) dropChosen();
	}

	/**
	 * Lists the tag `name`, checked, at once and clears the field; then makes it and puts it on.
	 * A refusal toasts, and puts back the list and what was typed.
	 */
	async function create(name: string) {
		const tag: ContentTag = {
			id: ContentTagIdSchema.parse(`pending:${name}`),
			name,
			createdAt: Date.now(),
		};
		holdTags([...shown, tag]);
		holdChosen([...chosen, tag.id]);
		setQuery("");

		/** Adds the tag `name` to the org and puts it on with the ones it has. */
		async function addTag() {
			const added = await api.addContentTag(name);
			await onTag([...chosen, added.id]);
		}

		const made = await toastFailure(addTag());
		if (made) return;
		dropTags();
		dropChosen();
		setQuery(name);
	}

	/**
	 * Takes the tag `id` off the list at once, then removes it from the org (off every idea and
	 * ref that has it); a refusal toasts and lists it again.
	 */
	async function remove(id: ContentTagId) {
		holdTags(shown.filter((tag) => tag.id !== id));
		const removed = await toastFailure(api.removeContentTag(id));
		if (!removed) dropTags();
	}

	/** Enter: the first row, a tag found, else creating what was typed. */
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
						onRemove={() => remove(tag.id)}
					/>
				))}
				<CreateRow name={name} onCreate={create} />
			</ul>
			<NoTags tags={tags} query={query} />
		</div>
	);
}

/**
 * One tag: a row to click, with a check while the idea has it; rename and remove show on hover,
 * renaming in place. A new name shows at once (hooks/optimistic/held.ts), until the tags load
 * again; a refusal toasts and puts back the old one.
 */
function TagRow({
	tag,
	chosen,
	onToggle,
	onRemove,
}: {
	/** The tag of the row. */
	tag: ContentTag;
	/** Whether it is on. */
	chosen: boolean;
	/** Puts it on, or takes it off. */
	onToggle: () => void;
	/** Removes it from the org. */
	onRemove: () => void;
}) {
	const [renaming, setRenaming] = useState(false);
	const [name, holdName, dropName] = useHeld(tag.name);

	/** Shows `next` at once, the field closing as if saved, then renames the tag to it. */
	function rename(next: string): Promise<boolean> {
		holdName(next);
		toastFailure(api.renameContentTag({ id: tag.id, name: next })).then((renamed) => {
			if (!renamed) dropName();
		});
		return Promise.resolve(true);
	}

	if (renaming)
		return <RenameField name={name} onRename={rename} onDone={() => setRenaming(false)} />;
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
					onClick={onRemove}
				/>
			</div>
		</li>
	);
}

/** A tag's row while it is renamed: its name as a field, taking the caret. */
function RenameField({
	name,
	onRename,
	onDone,
}: {
	/** Its name, as shown. */
	name: string;
	/** Renames it; whether the field may close. */
	onRename: (next: string) => Promise<boolean>;
	/** Closes the field. */
	onDone: () => void;
}) {
	return (
		<li className="rounded-sm px-2 py-1.5 ps-8">
			<Editable
				value={name}
				label="The tag's new name"
				singleLine
				focusOnMount
				save={onRename}
				onDone={onDone}
			/>
		</li>
	);
}

/** The check of a tag the idea has, in a fixed column so names line up either way. */
function Checked({ chosen }: { chosen: boolean }) {
	if (!chosen) return <span aria-hidden="true" className="size-4 shrink-0" />;
	return <Check aria-hidden="true" className="size-4 shrink-0 text-link" />;
}

/** "Create “Founders”", once what is typed names no tag. */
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

/** What to do with no tags yet: type one. */
function NoTags({ tags, query }: { tags: ContentTag[]; query: string }) {
	if (tags.length > 0 || query.trim() !== "") return null;
	return <p className="px-2 py-1.5 text-body-sm text-mute">Type a tag's name to create it.</p>;
}
