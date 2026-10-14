import { Button, IconButton, Skeleton } from "@xsocial/ui";
import { Pencil, Trash2 } from "lucide-react";
import { type FormEvent, useState } from "react";

import { api, attempt, type Tag } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Card } from "@/components/settings/card";
import { type Loaded, useCommand } from "@/hooks/command";

// The longest tag name the app takes (MAX_NAME_CHARS in src-tauri/src/models/tags.rs): it shows
// as a small label on each activity, so a sentence belongs in its description.
const MAX_NAME = 40;

// The user's tags, each a name and what it means, which Xsocial attaches to every new post and
// comment its description fits, with its suggestion. Each can be edited or removed (which takes
// it off every activity), and a new one added below them.
//
//   Tags
//   Job post   A lead's company hiring, or a job they share.      ✎ 🗑
//   Funding    A round raised by the lead's company.              ✎ 🗑
//   [Name      ] [What an activity must be about to get it      ] [Add]
export function Tags() {
	const [tags] = useCommand(api.tags);
	return (
		<Card
			title="Tags"
			help="Xsocial tags every new post and comment with each tag whose description fits it. Describe a tag as a test: what is in, and what is not."
			keywords={["label", "category", "topic", "job post"]}
		>
			<TagList tags={tags} />
			<AddTag />
		</Card>
	);
}

function TagList({ tags }: { tags: Loaded<Tag[]> }) {
	if (tags.state === "loading")
		return <Skeleton className="h-16 w-full" label="Loading the tags" />;
	if (tags.state === "failed") return <Unavailable what="the tags" />;
	if (tags.data.length === 0) {
		return (
			<p className="text-body-sm text-mute">
				No tags yet. Add one, e.g. "Job post": a lead's company hiring, or a job they share.
			</p>
		);
	}
	return (
		<ul className="flex flex-col gap-2">
			{tags.data.map((tag) => (
				<TagItem key={tag.id} tag={tag} />
			))}
		</ul>
	);
}

// A tag as its name and description with edit and delete buttons, or, while editing, its form.
function TagItem({ tag }: { tag: Tag }) {
	const [editing, setEditing] = useState(false);
	if (editing) return <EditTag tag={tag} onDone={() => setEditing(false)} />;
	return (
		<li className="flex items-start gap-3">
			<div className="min-w-0 flex-1">
				<p dir="auto" className="text-label-sm text-ink">
					{tag.name}
				</p>
				<p dir="auto" className="text-body-sm text-mute">
					{tag.description}
				</p>
			</div>
			<IconButton
				label={`Edit ${tag.name}`}
				icon={<Pencil aria-hidden="true" className="size-4" />}
				onClick={() => setEditing(true)}
			/>
			<IconButton
				label={`Remove ${tag.name}`}
				hint="Also takes it off every post and comment that has it."
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				onClick={() => attempt(() => api.removeTag(tag.id))}
			/>
		</li>
	);
}

function EditTag({ tag, onDone }: { tag: Tag; onDone: () => void }) {
	const [name, setName] = useState(tag.name);
	const [description, setDescription] = useState(tag.description);

	async function save(event: FormEvent) {
		event.preventDefault();
		if (await attempt(() => api.updateTag({ id: tag.id, name, description }))) onDone();
	}

	return (
		<li>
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
		</li>
	);
}

function AddTag() {
	const [name, setName] = useState("");
	const [description, setDescription] = useState("");

	async function add(event: FormEvent) {
		event.preventDefault();
		if (!(await attempt(() => api.addTag({ name, description })))) return;
		setName("");
		setDescription("");
	}

	return (
		<form onSubmit={add} className="flex flex-col gap-2 border-hairline border-t pt-3">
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
