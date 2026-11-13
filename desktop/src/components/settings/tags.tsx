import { Button, IconButton, Skeleton } from "@xsocial/ui";
import { Pencil, Trash2 } from "lucide-react";
import { type FormEvent, startTransition, useOptimistic, useState } from "react";

import { api, type Tag, toastFailure } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Block, Group, Row } from "@/components/settings/card";
import { type Change, changed, newTag, pending } from "@/components/settings/tagged";
import { type Loaded, useCommand } from "@/hooks/command";

// The longest tag name the app takes (MAX_NAME_CHARS in src-tauri/src/models/tags.rs): it shows
// as a small label on each activity, so a sentence belongs in its description.
const MAX_NAME = 40;

// The user's tags, each a name and what it means, which Xsocial attaches to every new post and
// comment its description fits, with its suggestion. Each is a row of the group, edited (a block
// in its place) or removed (which takes it off every activity) from its buttons; a new one is
// added in the last block. Every change is optimistic (AGENTS.md, React; tagged.ts): it shows at
// once, and holds until the tags load again; a refusal (a name taken) toasts, and the reload puts
// back what is true, a tag refused coming back into the form that added it.
//
//   Tags
//   Xsocial tags every new post and comment with each tag whose description fits it. …
//   ┌──────────────────────────────────────────────────────────────┐
//   │ Job post                                               ✎ 🗑   │
//   │ A lead's company hiring, or a job they share.                 │
//   ├──────────────────────────────────────────────────────────────┤
//   │ Add a tag                                                     │
//   │ [Name, e.g. Job post                                        ] │
//   │ [What a post or comment must be about to get it             ] │
//   │ (Add tag)                                                     │
//   └──────────────────────────────────────────────────────────────┘
export function Tags() {
	const [tags, reload] = useCommand(api.tags);
	const [shown, change] = useOptimistic(tags, changed);

	// Shows `made` at once, runs `command` (a refusal a toast, then `onRefused`), then holds
	// `made` until the tags have loaded again with what is true.
	const act: Act = (made, command, onRefused) => {
		startTransition(async () => {
			change(made);
			const done = await toastFailure(command());
			if (!done) onRefused?.();
			await reload();
		});
	};

	return (
		<Group
			title="Tags"
			help="Xsocial tags every new post and comment with each tag whose description fits it. Describe a tag as a test: what is in, and what is not."
		>
			<TagList tags={shown} act={act} />
			<AddTag act={act} />
		</Group>
	);
}

// Shows a change to the tags at once and runs its command, `onRefused` called if the app
// refuses it.
type Act = (made: Change, command: () => Promise<unknown>, onRefused?: () => void) => void;

function TagList({ tags, act }: { tags: Loaded<Tag[]>; act: Act }) {
	if (tags.state === "loading") {
		return (
			<Block>
				<Skeleton className="h-16 w-full" label="Loading the tags" />
			</Block>
		);
	}
	if (tags.state === "failed") {
		return (
			<Block>
				<Unavailable what="the tags" />
			</Block>
		);
	}
	if (tags.data.length === 0) {
		return (
			<Block>
				<p className="text-body-sm text-mute">
					No tags yet. Add one, e.g. "Job post": a lead's company hiring, or a job they share.
				</p>
			</Block>
		);
	}
	return (
		<>
			{tags.data.map((tag) => (
				<TagItem key={tag.id} tag={tag} act={act} />
			))}
		</>
	);
}

// A tag as a row, its name and description, with edit and delete buttons, held still while a
// tag just added waits for the app's answer (its id); while editing, its form, as a block in its
// place.
function TagItem({ tag, act }: { tag: Tag; act: Act }) {
	const [editing, setEditing] = useState(false);
	if (editing) return <EditTag tag={tag} act={act} onDone={() => setEditing(false)} />;
	return (
		<Row label={tag.name} help={tag.description}>
			<IconButton
				label={`Edit ${tag.name}`}
				icon={<Pencil aria-hidden="true" className="size-4" />}
				disabled={pending(tag)}
				onClick={() => setEditing(true)}
			/>
			<IconButton
				label={`Remove ${tag.name}`}
				hint="Also takes it off every post and comment that has it."
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				disabled={pending(tag)}
				onClick={() => act({ kind: "remove", id: tag.id }, () => api.removeTag(tag.id))}
			/>
		</Row>
	);
}

// The tag's form: saving closes it at once, the row showing the edit.
function EditTag({ tag, act, onDone }: { tag: Tag; act: Act; onDone: () => void }) {
	const [name, setName] = useState(tag.name);
	const [description, setDescription] = useState(tag.description);

	function save(event: FormEvent) {
		event.preventDefault();
		const edit = { id: tag.id, name, description };
		act({ kind: "update", ...edit }, () => api.updateTag(edit));
		onDone();
	}

	return (
		<Block label={`Edit ${tag.name}`}>
			<form onSubmit={save} className="flex flex-col gap-2">
				<TagFields
					name={name}
					description={description}
					onName={setName}
					onDescription={setDescription}
				/>
				<div className="flex gap-2">
					<Button variant="primary" type="submit" disabled={!complete(name, description)}>
						Save
					</Button>
					<Button variant="ghost" onClick={onDone}>
						Cancel
					</Button>
				</div>
			</form>
		</Block>
	);
}

// The form adding a tag: added, it shows last in the list at once and the form empties; refused,
// what was typed comes back into it to fix.
function AddTag({ act }: { act: Act }) {
	const [name, setName] = useState("");
	const [description, setDescription] = useState("");

	function add(event: FormEvent) {
		event.preventDefault();
		const typed = { name, description };
		const tag = newTag({ ...typed, id: crypto.randomUUID(), now: Date.now() });
		act(
			{ kind: "add", tag },
			() => api.addTag(typed),
			() => typedBack(typed),
		);
		typedBack({ name: "", description: "" });
	}

	// Puts a name and description into the form: emptied once added, or back as typed once refused.
	function typedBack(typed: { name: string; description: string }) {
		setName(typed.name);
		setDescription(typed.description);
	}

	return (
		<Block label="Add a tag">
			<form onSubmit={add} className="flex flex-col gap-2">
				<TagFields
					name={name}
					description={description}
					onName={setName}
					onDescription={setDescription}
				/>
				<div>
					<Button variant="ghost" type="submit" disabled={!complete(name, description)}>
						Add tag
					</Button>
				</div>
			</form>
		</Block>
	);
}

// Whether a tag can be saved: it needs a name and a description, spaces aside.
function complete(name: string, description: string): boolean {
	return name.trim() !== "" && description.trim() !== "";
}

function TagFields({
	name,
	description,
	onName,
	onDescription,
}: {
	name: string;
	description: string;
	onName: (name: string) => void;
	onDescription: (description: string) => void;
}) {
	return (
		<>
			<input
				aria-label="Tag name"
				dir="auto"
				type="text"
				maxLength={MAX_NAME}
				value={name}
				placeholder="Name, e.g. Job post"
				onChange={(event) => onName(event.currentTarget.value)}
				className="h-8 rounded-sm border border-hairline bg-canvas-elevated px-3 text-body-md text-ink placeholder:text-faint"
			/>
			<textarea
				aria-label="What the tag means"
				dir="auto"
				rows={2}
				value={description}
				placeholder="What a post or comment must be about to get it, e.g. A lead's company hiring, or a job they share; not a post about hiring in general."
				onChange={(event) => onDescription(event.currentTarget.value)}
				className="rounded-sm border border-hairline bg-canvas-elevated p-3 text-body-md text-ink placeholder:text-faint"
			/>
		</>
	);
}
