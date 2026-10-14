import { Button, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { api, attempt, type Knowledge } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Card } from "@/components/settings/card";
import type { Loaded } from "@/hooks/command";

// The user's instructions, followed in every comment and reply written for them and in the
// agent's chats: who they are, how they write, what to stay away from.
export function Instructions({ knowledge }: { knowledge: Loaded<Knowledge> }) {
	return (
		<Card
			title="Your instructions"
			help="Followed in every comment and reply Xsocial writes for you, and in its chats: who you are, how you write, what to stay away from. What makes a post important, and how to tag it, go in Importance and Tags below."
		>
			<InstructionsBody knowledge={knowledge} />
		</Card>
	);
}

function InstructionsBody({ knowledge }: { knowledge: Loaded<Knowledge> }) {
	if (knowledge.state === "loading") {
		return <Skeleton className="h-32 w-full" label="Loading your instructions" />;
	}
	if (knowledge.state === "failed") return <Unavailable what="your instructions" />;
	return <InstructionsForm saved={knowledge.data.instructions} />;
}

// The instructions in a box to edit, saved with Save; Cancel goes back to what is saved.
function InstructionsForm({ saved }: { saved: string | null }) {
	// The user's edit; null while they have not changed what is saved.
	const [draft, setDraft] = useState<string | null>(null);
	const text = shown(draft, saved);
	const changed = draft !== null && draft.trim() !== shown(null, saved);

	async function save() {
		if (await attempt(() => api.setInstructions(text))) setDraft(null);
	}

	return (
		<div className="flex flex-col gap-3">
			<textarea
				aria-label="Your instructions"
				dir="auto"
				rows={6}
				value={text}
				onChange={(event) => setDraft(event.currentTarget.value)}
				placeholder={PLACEHOLDER}
				className="rounded-sm border border-hairline bg-canvas-elevated p-3 text-body-md text-ink placeholder:text-faint"
			/>
			<SaveActions changed={changed} onSave={save} onCancel={() => setDraft(null)} />
		</div>
	);
}

const PLACEHOLDER = `I'm the founder of a hiring platform in Cairo. Write the way I talk: warm, direct, no corporate words. In Arabic, use Egyptian dialect. Never comment on politics.`;

// What the box shows: the user's edit, or else what is saved, or else nothing yet.
function shown(draft: string | null, saved: string | null): string {
	if (draft !== null) return draft;
	if (saved !== null) return saved;
	return "";
}

function SaveActions({
	changed,
	onSave,
	onCancel,
}: {
	changed: boolean;
	onSave: () => void;
	onCancel: () => void;
}) {
	if (!changed) return null;
	return (
		<div className="flex gap-2">
			<Button variant="primary" onClick={onSave}>
				Save
			</Button>
			<Button variant="ghost" onClick={onCancel}>
				Cancel
			</Button>
		</div>
	);
}
