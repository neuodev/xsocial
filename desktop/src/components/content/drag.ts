import {
	type Announcements,
	type CollisionDetection,
	closestCenter,
	type DroppableContainer,
	PointerSensor,
	pointerWithin,
} from "@dnd-kit/core";
import { IdeaGroupIdSchema } from "@xsocial/common";
import { z } from "zod";

import { IdeaSchema } from "@/api";
import { summary } from "@/components/content/board";

// Dragging on the Ideas board (dnd-kit): what each card and column carries while dragged and
// dropped on, the pointer that starts a drag, and which card or column a drag is over.

// What a card or a column carries: a card, its idea and its place as shown; a column, its group,
// its name (for screen readers) and how many cards it shows. Not strict: dnd-kit adds its own
// `sortable` field to each.
const DraggedSchema = z.discriminatedUnion("type", [
	z.object({
		type: z.literal("idea"),
		groupId: IdeaGroupIdSchema,
		index: z.number(),
		idea: IdeaSchema,
	}),
	z.object({
		type: z.literal("group"),
		groupId: IdeaGroupIdSchema,
		name: z.string(),
		count: z.number(),
	}),
]);

export type Dragged = z.infer<typeof DraggedSchema>;

// What a draggable or a drop target carries, read: null for anything else.
export function dragged(data: unknown): Dragged | null {
	const parsed = DraggedSchema.safeParse(data);
	if (!parsed.success) return null;
	return parsed.data;
}

// The pointer starting a drag: the main button, anywhere on a card or a column's header, but in
// a field being typed in, where pressing and moving selects text instead. A press that moves
// less than a few pixels is a click (`activationConstraint` in ideas.tsx), which edits the card.
export class BoardPointer extends PointerSensor {
	static activators: typeof PointerSensor.activators = [
		{
			eventName: "onPointerDown",
			handler: ({ nativeEvent: event }, { onActivation }) => {
				if (!event.isPrimary || event.button !== 0 || typing(event.target)) return false;
				onActivation?.({ event });
				return true;
			},
		},
	];
}

// Whether `target` is a field being typed in: a plain one, or within a rich one
// (`contenteditable`, editor/field.tsx), the press landing on its text.
function typing(target: EventTarget | null): boolean {
	const field = target instanceof HTMLTextAreaElement || target instanceof HTMLInputElement;
	if (field) return target === document.activeElement;
	if (!(target instanceof Element)) return false;
	const rich = target.closest('[contenteditable="true"]');
	return rich !== null && rich === document.activeElement;
}

// Which drop target a drag is over.
//
// - A column dragged: the column nearest it.
// - A card dragged: the column under the pointer (else the nearest), then in it the card nearest
//   the pointer, or the column itself when it shows none, or the pointer is below its last card
//   (the card goes to the bottom).
export const collide: CollisionDetection = (args) => {
	const of = (type: Dragged["type"]) =>
		args.droppableContainers.filter((container) => dragged(container.data.current)?.type === type);
	const columns = of("group");
	if (dragged(args.active.data.current)?.type === "group") {
		return closestCenter({ ...args, droppableContainers: columns });
	}
	const under = pointerWithin({ ...args, droppableContainers: columns });
	const column = under.at(0) ?? closestCenter({ ...args, droppableContainers: columns }).at(0);
	if (column === undefined) return [];
	const cards = of("idea").filter(
		(container) => groupOf(container) === groupOf(columns.find((each) => each.id === column.id)),
	);
	const pointer = args.pointerCoordinates;
	const below =
		pointer !== null &&
		cards.every((card) => {
			const rect = args.droppableRects.get(card.id);
			return rect === undefined || rect.bottom < pointer.y;
		});
	if (cards.length === 0 || below) return [column];
	return closestCenter({ ...args, droppableContainers: cards });
};

// What screen readers hear as a card or a column is dragged, by its name rather than its id:
// "Picked up Why we hire slowly.", "Why we hire slowly is over Drafting.".
export const announcements: Announcements = {
	onDragStart: ({ active }) => `Picked up ${named(active)}.`,
	onDragOver: ({ active, over }) => {
		if (over === null) return `${named(active)} is no longer over a place to drop it.`;
		return `${named(active)} is over ${named(over)}.`;
	},
	onDragEnd: ({ active, over }) => {
		if (over === null) return `${named(active)} was dropped where it was.`;
		return `${named(active)} was dropped on ${named(over)}.`;
	},
	onDragCancel: ({ active }) => `Moving ${named(active)} was cancelled; it is back where it was.`,
};

// A card's or a column's name: an idea's first line, a group's name.
function named(item: { data: { current: unknown } }): string {
	const data = dragged(item.data.current);
	if (data === null) return "the item";
	if (data.type === "idea") return `“${summary(data.idea.body)}”`;
	return data.name;
}

// The group a card or a column belongs to; null for anything else.
function groupOf(container: DroppableContainer | undefined): string | null {
	if (container === undefined) return null;
	const data = dragged(container.data.current);
	if (data === null) return null;
	return data.groupId;
}
