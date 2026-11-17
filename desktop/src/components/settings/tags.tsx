import { type Subject, SubjectTagIdSchema } from "@xsocial/common";
import { Button, IconButton, INPUT, Skeleton, TEXTAREA } from "@xsocial/ui";
import { Pencil, Trash2 } from "lucide-react";
import { type FormEvent, startTransition, useOptimistic, useState } from "react";

import { api, toastFailure } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Block, Group, Row } from "@/components/settings/card";
import { type Change, changed, type Named, newTag, pending } from "@/components/settings/tagged";
import { type Loaded, useCommand } from "@/hooks/command";

/**
 * The longest tag name the app takes, in characters (MAX_NAME_CHARS in packages/core/src/tags.rs):
 * it shows as a small label, so a sentence belongs in its description.
 */
const MAX_NAME_CHARS = 40;

/**
 * A set of tags as Settings › AI lists it: the activities' (Xsocial tags every new post and
 * comment), the leads' and the companies' (each tagged by hand or by the agent), all the org's.
 * What it lists, how it changes them and what it says differ; the rest is one screen
 * (`TagGroup`).
 */
type TagSet = {
	/** Its load's key, apart from the other sets'. */
	key: string;
	/** The group's heading: "Lead tags". */
	title: string;
	/** The line under it, saying what the set is for. */
	help: string;
	/** What it says with no tag, with an example. */
	empty: string;
	/** The name field's placeholder: "Name, e.g. Decision maker". */
	nameHint: string;
	/** The description field's placeholder. */
	descriptionHint: string;
	/** What removing one also does. */
	removeHint: string;
	load: () => Promise<Named[]>;
	add: (typed: { name: string; description: string }) => Promise<unknown>;
	update: (edit: { id: string; name: string; description: string }) => Promise<unknown>;
	remove: (id: string) => Promise<unknown>;
};

/** The activities' tags: what Xsocial tags every new post and comment with. */
const ACTIVITY_TAGS: TagSet = {
	key: "activity",
	title: "Tags",
	help: "Xsocial tags every new post and comment with each tag whose description fits it. Describe a tag as a test: what is in, and what is not.",
	empty: `No tags yet. Add one, e.g. "Job post": a lead's company hiring, or a job they share.`,
	nameHint: "Name, e.g. Job post",
	descriptionHint:
		"What a post or comment must be about to get it, e.g. A lead's company hiring, or a job they share; not a post about hiring in general.",
	removeHint: "Also takes it off every post and comment that has it.",
	load: api.tags,
	add: api.addTag,
	update: api.updateTag,
	remove: api.removeTag,
};

/** What each subject's set says. */
const WORDS_BY_SUBJECT: Record<
	Subject,
	Pick<TagSet, "title" | "help" | "empty" | "nameHint" | "descriptionHint" | "removeHint">
> = {
	lead: {
		title: "Lead tags",
		help: "Tag your leads by who they are to you, on their profile or by asking the agent, which tags by each tag's description.",
		empty: `No lead tags yet. Add one, e.g. "Decision maker": signs off on what their team buys.`,
		nameHint: "Name, e.g. Decision maker",
		descriptionHint:
			"What a lead must be to get it, e.g. Signs off on what their team buys; not someone who only uses it.",
		removeHint: "Also takes it off every lead that has it.",
	},
	company: {
		title: "Company tags",
		help: "Tag the companies you follow, on their page or by asking the agent, which tags by each tag's description.",
		empty: `No company tags yet. Add one, e.g. "Hiring": has open roles in engineering or product.`,
		nameHint: "Name, e.g. Hiring",
		descriptionHint:
			"What a company must be to get it, e.g. Has open roles in engineering or product; not a single internship.",
		removeHint: "Also takes it off every company that has it.",
	},
};

/**
 * The leads' or the companies' tags (api/src/tagging.rs), each changed through the same commands
 * with its subject. The list holds every set's tags alike (`Named`), so a tag's id is read back
 * into its kind as it goes to the app.
 */
function subjectSet(subject: Subject): TagSet {
	return {
		key: subject,
		...WORDS_BY_SUBJECT[subject],
		load: () => api.subjectTags(subject),
		add: (typed) => api.addSubjectTag({ subject, ...typed }),
		update: (edit) =>
			api.updateSubjectTag({ subject, ...edit, id: SubjectTagIdSchema.parse(edit.id) }),
		remove: (id) => api.removeSubjectTag({ subject, id: SubjectTagIdSchema.parse(id) }),
	};
}

/**
 * The activities' tags: Settings › AI.
 *
 *   Tags
 *   Xsocial tags every new post and comment with each tag whose description fits it. …
 *   ╭──────────────────────────────────────────────────────────────╮
 *   │ Job post                                               ✎ 🗑   │
 *   │ A lead's company hiring, or a job they share.                 │
 *   │ ────────────────────────────────────────────────────────────  │
 *   │ Add a tag                                                     │
 *   │ [Name, e.g. Job post                                        ] │
 *   │ [What a post or comment must be about to get it             ] │
 *   │ (Add tag)                                                     │
 *   ╰──────────────────────────────────────────────────────────────╯
 */
export function Tags() {
	return <TagGroup set={ACTIVITY_TAGS} />;
}

/** The leads' tags, below the activities': "Decision maker", "Champion". */
export function LeadTags() {
	return <TagGroup set={subjectSet("lead")} />;
}

/** The companies' tags, below the leads': "Hiring", "Customer". */
export function CompanyTags() {
	return <TagGroup set={subjectSet("company")} />;
}

/**
 * A set's tags, each a name and what it means. Each is a row of the group, edited (a block in its
 * place) or removed from its buttons; a new one is added in the last block. Every change is
 * optimistic (AGENTS.md, React; tagged.ts): it shows at once, and holds until the tags load
 * again; a refusal (a name taken) toasts, and the reload puts back what is true, a tag refused
 * coming back into the form that added it.
 */
function TagGroup({ set }: { set: TagSet }) {
	const [tags, reload] = useCommand(set.load, set.key, { topics: ["tags"] });
	const [shown, change] = useOptimistic<Loaded<Named[]>, Change>(tags, changed);

	/**
	 * Shows `made` at once, runs `command` (a refusal a toast, then `onRefused`), then holds `made`
	 * until the tags have loaded again with what is true.
	 */
	const act: Act = (made, command, onRefused) => {
		startTransition(async () => {
			change(made);
			const done = await toastFailure(command());
			if (!done) onRefused?.();
			await reload();
		});
	};

	return (
		<Group title={set.title} help={set.help}>
			<TagList tags={shown} set={set} act={act} />
			<AddTag set={set} act={act} />
		</Group>
	);
}

/**
 * Shows a change to the tags at once and runs its command, `onRefused` called if the app
 * refuses it.
 */
type Act = (made: Change, command: () => Promise<unknown>, onRefused?: () => void) => void;

/** The set's tags as rows; its skeleton while they load, why not, or what it says with none. */
function TagList({ tags, set, act }: { tags: Loaded<Named[]>; set: TagSet; act: Act }) {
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
				<p className="text-body-sm text-mute">{set.empty}</p>
			</Block>
		);
	}
	return (
		<>
			{tags.data.map((tag) => (
				<TagItem key={tag.id} tag={tag} set={set} act={act} />
			))}
		</>
	);
}

/**
 * A tag as a row, its name and description, with edit and delete buttons, held still while a tag
 * just added waits for the app's answer (its id); while editing, its form, as a block in its
 * place.
 */
function TagItem({ tag, set, act }: { tag: Named; set: TagSet; act: Act }) {
	const [editing, setEditing] = useState(false);
	if (editing) return <EditTag tag={tag} set={set} act={act} onDone={() => setEditing(false)} />;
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
				hint={set.removeHint}
				icon={<Trash2 aria-hidden="true" className="size-4" />}
				disabled={pending(tag)}
				onClick={() => act({ kind: "remove", id: tag.id }, () => set.remove(tag.id))}
			/>
		</Row>
	);
}

/** The tag's form: saving closes it at once, the row showing the edit. */
function EditTag({
	tag,
	set,
	act,
	onDone,
}: {
	/** The tag edited. */
	tag: Named;
	/** Its set, which saves it. */
	set: TagSet;
	/** Shows the edit at once and saves it. */
	act: Act;
	/** Closes the form. */
	onDone: () => void;
}) {
	const [name, setName] = useState(tag.name);
	const [description, setDescription] = useState(tag.description);

	/** Saves the edit, the row showing it at once. */
	function save(event: FormEvent) {
		event.preventDefault();
		const edit = { id: tag.id, name, description };
		act({ kind: "update", ...edit }, () => set.update(edit));
		onDone();
	}

	return (
		<Block label={`Edit ${tag.name}`}>
			<form onSubmit={save} className="flex flex-col gap-2">
				<TagFields
					set={set}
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

/**
 * The form adding a tag: added, it shows last in the list at once and the form empties; refused,
 * what was typed comes back into it to fix.
 */
function AddTag({ set, act }: { set: TagSet; act: Act }) {
	const [name, setName] = useState("");
	const [description, setDescription] = useState("");

	/** Adds what was typed, last in the list at once, and empties the form. */
	function add(event: FormEvent) {
		event.preventDefault();
		const typed = { name, description };
		act(
			{ kind: "add", tag: newTag({ ...typed, id: crypto.randomUUID() }) },
			() => set.add(typed),
			() => typedBack(typed),
		);
		typedBack({ name: "", description: "" });
	}

	/** Puts a name and description into the form: emptied once added, or back once refused. */
	function typedBack(typed: { name: string; description: string }) {
		setName(typed.name);
		setDescription(typed.description);
	}

	return (
		<Block label="Add a tag">
			<form onSubmit={add} className="flex flex-col gap-2">
				<TagFields
					set={set}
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

/** Whether a tag can be saved: it needs a name and a description, spaces aside. */
function complete(name: string, description: string): boolean {
	return name.trim() !== "" && description.trim() !== "";
}

/** A tag's name and description fields, with its set's placeholders. */
function TagFields({
	set,
	name,
	description,
	onName,
	onDescription,
}: {
	/** The set, whose placeholders the fields show. */
	set: TagSet;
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
				maxLength={MAX_NAME_CHARS}
				value={name}
				placeholder={set.nameHint}
				onChange={(event) => onName(event.currentTarget.value)}
				className={INPUT}
			/>
			<textarea
				aria-label="What the tag means"
				dir="auto"
				rows={2}
				value={description}
				placeholder={set.descriptionHint}
				onChange={(event) => onDescription(event.currentTarget.value)}
				className={TEXTAREA}
			/>
		</>
	);
}
