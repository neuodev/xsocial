import {
	closestCenter,
	DndContext,
	type DragEndEvent,
	KeyboardSensor,
	PointerSensor,
	useSensor,
	useSensors,
} from "@dnd-kit/core";
import {
	SortableContext,
	sortableKeyboardCoordinates,
	useSortable,
	verticalListSortingStrategy,
} from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { Button, Editable, IconButton, Skeleton, TextEditor } from "@xsocial/ui";
import { GripVertical, Trash2 } from "lucide-react";
import { type FormEvent, startTransition, useOptimistic, useState } from "react";

import { api, type Layer, toastFailure } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Block } from "@/components/settings/card";
import {
	added,
	changed,
	type Line,
	linesOf,
	MAX_DESCRIPTION,
	MAX_LAYERS,
	moved,
	removed,
	savedOf,
} from "@/components/settings/layered";
import { type Loaded, useCommand } from "@/hooks/command";

// A repository's layers, a block under its row in Settings › GitHub (github.tsx): the order its
// pull requests' changed files are read in (docs/pulls.md), the base first, each a line with its
// place, its name and its description, in markdown, which is how a changed file is placed in it.
// Each is renamed and described where it shows (`Editable`, the description in the rich text
// field's markdown), dragged by its handle into order, and removed; a new one is added at the
// end. Every change is optimistic (AGENTS.md, React): it shows at once, the list is saved whole,
// each layer by its id, and held until the list loads again; a refusal (a member, a name twice)
// is said in a toast, and the reload puts back what is true. The admins' to change: the API
// refuses a member, as for the repositories.
//
//   Layers
//   The order a pull request's changed files are read in, the base first: …
//   ⠿ 1  Schema                                                     🗑
//        SQL migrations under `api/migrations`
//   ⠿ 2  Models                                                     🗑
//        Queries under `api/src/models`
//   [Name, e.g. UI                ]
//   [Which files it holds, e.g. React under `desktop/src`]
//   (Add layer)

// How far the pointer moves before a press on a handle starts a drag, in pixels: a click on it
// stays a click.
const DRAG_DISTANCE = 4;

export function RepositoryLayers({ repository }: { repository: string }) {
	const [layers, reload] = useCommand(() => api.repositoryLayers(repository), repository);
	const [shown, show] = useOptimistic(shownOf(layers), toShown);

	// Shows `next` at once, saves it whole (a refusal a toast), then holds it until the layers
	// have loaded again with what is true.
	function act(next: Line[]) {
		startTransition(async () => {
			show(next);
			await toastFailure(api.setRepositoryLayers({ repository, layers: savedOf(next) }));
			await reload();
		});
	}

	return (
		<Block
			label="Layers"
			help="The order a pull request's changed files are read in, the base first. Each file goes to the layer its description fits; what fits none goes to Other, last."
		>
			<Shown shown={shown} act={act} />
		</Block>
	);
}

// The layers as the app answered them, as the list shows them; loading or failed as they are.
function shownOf(layers: Loaded<Layer[]>): Loaded<Line[]> {
	if (layers.state !== "ready") return layers;
	return { state: "ready", data: linesOf(layers.data) };
}

// What an action shows before the app answers: the list it made, whole. Applied again to each
// fresh answer while the action is pending, it gives the same list: idempotent.
function toShown(_shown: Loaded<Line[]>, next: Line[]): Loaded<Line[]> {
	return { state: "ready", data: next };
}

// The list while it loads, rows in its shape; that it couldn't be loaded (its toast says why);
// then the layers, and the form adding one.
function Shown({ shown, act }: { shown: Loaded<Line[]>; act: (next: Line[]) => void }) {
	if (shown.state === "loading") return <LinesSkeleton />;
	if (shown.state === "failed") return <Unavailable what="the layers" />;
	return (
		<>
			<Lines lines={shown.data} act={act} />
			<AddLayer lines={shown.data} act={act} />
		</>
	);
}

// The layers in their order, dragged by their handles (dnd-kit), by the pointer or the keyboard
// (Space picks one up and drops it, the arrows move it); none says what that means.
function Lines({ lines, act }: { lines: Line[]; act: (next: Line[]) => void }) {
	const sensors = useSensors(
		useSensor(PointerSensor, { activationConstraint: { distance: DRAG_DISTANCE } }),
		useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
	);

	// Dropped on another layer: moved to its place.
	function end(event: DragEndEvent) {
		if (event.over === null || event.active.id === event.over.id) return;
		act(moved(lines, String(event.active.id), String(event.over.id)));
	}

	if (lines.length === 0) {
		return (
			<p className="text-body-sm text-mute">
				No layers yet: every changed file goes to Other. Add the base first, e.g. Schema: the SQL
				migrations.
			</p>
		);
	}
	return (
		<DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={end}>
			<SortableContext items={lines.map((line) => line.key)} strategy={verticalListSortingStrategy}>
				<ol aria-label="Layers, in their order" className="flex flex-col gap-1">
					{lines.map((line, index) => (
						<LayerLine key={line.key} line={line} place={index + 1} lines={lines} act={act} />
					))}
				</ol>
			</SortableContext>
		</DndContext>
	);
}

// One layer: its handle, its place, its name and description (each saved as it is left), and
// its remove button.
function LayerLine({
	line,
	place,
	lines,
	act,
}: {
	line: Line;
	place: number;
	lines: Line[];
	act: (next: Line[]) => void;
}) {
	const sortable = useSortable({ id: line.key });

	// Each word saved by the list, at once: `Editable` shows it until the list's value comes.
	async function rename(name: string) {
		act(changed(lines, line.key, { name }));
		return true;
	}
	async function describe(description: string) {
		act(changed(lines, line.key, { description }));
		return true;
	}

	return (
		<li
			ref={sortable.setNodeRef}
			style={{
				transform: CSS.Translate.toString(sortable.transform),
				transition: sortable.transition,
			}}
			data-dragging={sortable.isDragging}
			className="flex items-start gap-2 rounded-sm bg-canvas-elevated py-1 data-[dragging=true]:opacity-60"
		>
			<button
				type="button"
				ref={sortable.setActivatorNodeRef}
				{...sortable.attributes}
				{...sortable.listeners}
				aria-label={`Move ${line.name}`}
				className="mt-0.5 flex size-6 shrink-0 cursor-grab items-center justify-center rounded-sm text-mute hover:bg-hairline-soft hover:text-ink active:cursor-grabbing"
			>
				<GripVertical aria-hidden="true" className="size-4" />
			</button>
			<span className="mt-1 w-4 shrink-0 text-end text-body-sm text-mute tabular-nums">
				{place}
			</span>
			<div className="flex min-w-0 flex-1 flex-col gap-0.5">
				<Editable
					value={line.name}
					save={rename}
					label={`${line.name}'s name`}
					singleLine
					className="text-label-sm text-ink"
				/>
				<Editable
					value={line.description}
					save={describe}
					label={`${line.name}'s description`}
					format="markdown"
					className="text-body-sm text-body"
				/>
			</div>
			<IconButton
				label={`Remove ${line.name}`}
				hint="Its files go to the layers left, or to Other."
				size="sm"
				icon={<Trash2 aria-hidden="true" className="size-3.5" />}
				onClick={() => act(removed(lines, line.key))}
			/>
		</li>
	);
}

// A new layer at the end: its name, and its description in the rich text field's markdown; added
// once both are written, the description at most 300 characters, while there are fewer than 12.
function AddLayer({ lines, act }: { lines: Line[]; act: (next: Line[]) => void }) {
	const [name, setName] = useState("");
	const [description, setDescription] = useState("");

	function add(event: FormEvent) {
		event.preventDefault();
		const layer = {
			key: `new-${crypto.randomUUID()}`,
			name: name.trim(),
			description: description.trim(),
		};
		act(added(lines, layer));
		setName("");
		setDescription("");
	}

	const full = lines.length >= MAX_LAYERS;
	const ready = name.trim() !== "" && description.trim() !== "" && !full;
	const long = description.trim().length > MAX_DESCRIPTION;
	return (
		<form onSubmit={add} aria-label="Add a layer" className="flex flex-col gap-2">
			<input
				aria-label="The new layer's name"
				type="text"
				dir="auto"
				value={name}
				disabled={full}
				placeholder="Name, e.g. UI"
				onChange={(event) => setName(event.currentTarget.value)}
				className="h-8 rounded-sm border border-hairline bg-canvas-elevated px-3 text-body-md text-ink placeholder:text-faint focus:border-mute focus:outline-none disabled:opacity-60"
			/>
			<div className="rounded-sm border border-hairline bg-canvas-elevated px-3 py-1.5 focus-within:border-mute">
				<TextEditor
					value={description}
					onChange={setDescription}
					label="The new layer's description"
					placeholder="Which files it holds, e.g. React under desktop/src"
					format="markdown"
					className="text-body-md text-ink"
				/>
			</div>
			<AddFooter full={full} long={long} ready={ready && !long} />
		</form>
	);
}

// The add button, and why it can't add when it can't: the list full, or the description too long.
function AddFooter({ full, long, ready }: { full: boolean; long: boolean; ready: boolean }) {
	return (
		<div className="flex items-center gap-3">
			<Button variant="ghost" type="submit" disabled={!ready}>
				Add layer
			</Button>
			<Why full={full} long={long} />
		</div>
	);
}

function Why({ full, long }: { full: boolean; long: boolean }) {
	if (full) return <p className="text-body-sm text-mute">A repository has at most 12 layers.</p>;
	if (long) {
		return (
			<p className="text-body-sm text-mute">
				A description is at most {MAX_DESCRIPTION} characters.
			</p>
		);
	}
	return null;
}

// Two rows in the shape of a layer, while the layers load.
function LinesSkeleton() {
	return (
		<div className="flex flex-col gap-3">
			<Skeleton className="h-10 w-full" label="Loading the layers" />
			<Skeleton className="h-10 w-5/6" />
		</div>
	);
}
