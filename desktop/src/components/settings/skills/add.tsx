import { Button } from "@xsocial/ui";
import { Upload } from "lucide-react";
import { type FormEvent, useState } from "react";

import { api, toastFailure } from "@/api";
import { Block, Group, Row } from "@/components/settings/card";

// The ways to add a skill, one row each: a file chosen with the system's picker (the page's
// primary action), a GitHub folder's address, or written in the app (`onWrite` opens the editor
// on a new SKILL.md). A skill of a name the org has already is saved as its new version, so
// adding one again (importing it again from GitHub) updates it.
export function Adding({ onWrite }: { onWrite: () => void }) {
	return (
		<Group
			title="Add a skill"
			help="A skill teaches the agent and the writer one kind of task: a folder with a SKILL.md (its name, what it does and when to use it, then its instructions) and the files it points to, as Anthropic's skills are. Every member of the org uses it, so only an admin adds one with scripts."
		>
			<FromFile />
			<FromGithub />
			<Row label="Write one" help="Its SKILL.md, written here.">
				<Button variant="ghost" onClick={onWrite}>
					Write
				</Button>
			</Row>
		</Group>
	);
}

// A file chosen with the system's picker; the button spins until it is added.
function FromFile() {
	const [adding, setAdding] = useState(false);
	async function pick() {
		setAdding(true);
		await toastFailure(api.pickSkill());
		setAdding(false);
	}
	return (
		<Row label="From a file" help=".zip, .skill or SKILL.md; or drop one on this page.">
			<Button variant="primary" icon={<Upload aria-hidden="true" />} busy={adding} onClick={pick}>
				Choose file
			</Button>
		</Row>
	);
}

// A GitHub folder's address. Importing downloads the repository first, which takes a few
// seconds, so the button spins meanwhile; an address that makes no skill stays in the field, with
// a toast saying why.
function FromGithub() {
	const [address, setAddress] = useState("");
	const [importing, setImporting] = useState(false);

	async function submit(event: FormEvent) {
		event.preventDefault();
		setImporting(true);
		const imported = await toastFailure(api.importSkill(address));
		if (imported) setAddress("");
		setImporting(false);
	}

	return (
		<Block label="From GitHub" help="The address of a skill's folder in a public repository.">
			<form onSubmit={submit} className="flex gap-3">
				<input
					aria-label="A skill's folder on GitHub"
					type="text"
					inputMode="url"
					autoComplete="off"
					value={address}
					onChange={(event) => setAddress(event.currentTarget.value)}
					placeholder="https://github.com/anthropics/skills/tree/main/skills/pptx"
					className="h-8 min-w-0 flex-1 rounded-sm border border-hairline bg-canvas-elevated px-3 text-body-md text-ink placeholder:text-faint"
				/>
				<Button variant="ghost" type="submit" busy={importing} disabled={address.trim() === ""}>
					Import
				</Button>
			</form>
		</Block>
	);
}
