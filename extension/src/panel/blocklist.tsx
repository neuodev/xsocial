import { safe, safeAsync } from "@xsocial/common";
import { Button, IconButton, Skeleton } from "@xsocial/ui";
import { X } from "lucide-react";
import { type FormEvent, useCallback, useEffect, useState } from "react";

import type { Blocked, BlockedAdded } from "@/desktop";
import { desktop } from "@/panel/connection";

// The blocklist as last read from the app, or why it could not be.
type Loaded =
	| { state: "loading" }
	| { state: "ready"; blocked: Blocked[] }
	| { state: "failed"; error: string };

// Reads the blocklist from the app, and again on `reload`.
function useBlocklist() {
	const [loaded, setLoaded] = useState<Loaded>({ state: "loading" });

	const reload = useCallback(async () => {
		const read = await safeAsync(() => desktop().listBlocklist());
		if (read.errored()) setLoaded({ state: "failed", error: read.error().message });
		else setLoaded({ state: "ready", blocked: read.unwrap() });
	}, []);

	useEffect(() => {
		void reload();
	}, [reload]);

	return { loaded, reload };
}

// The profiles never to be added as leads: kept by the desktop app, so adding one is refused
// wherever it comes from (this panel, adding as you visit, Claude, the app's window). Profiles go
// in as links, several at once if pasted; each listed one can be taken off again.
export function Blocklist() {
	const { loaded, reload } = useBlocklist();
	return (
		<div className="flex flex-col gap-3">
			<div>
				<p className="text-label-sm text-ink">Blocklist</p>
				<p className="text-body-sm text-mute">
					LinkedIn profiles never to add as leads, from here, as you visit them, or by Claude.
					Blocking someone who is a lead takes them off your leads.
				</p>
			</div>
			<BlockForm onBlocked={reload} />
			<BlockedList loaded={loaded} onChanged={reload} />
		</div>
	);
}

// Blocks the profiles typed or pasted, one per line or separated by spaces or commas, and says
// what came of it.
function BlockForm({ onBlocked }: { onBlocked: () => void }) {
	const [draft, setDraft] = useState("");
	const [said, setSaid] = useState<string | null>(null);

	async function block(event: FormEvent) {
		event.preventDefault();
		const profiles = draft.split(/[\s,]+/).filter((entry) => entry.length > 0);
		if (profiles.length === 0) return;
		const result = await safeAsync(() => desktop().block(profiles));
		if (result.errored()) return setSaid(result.error().message);
		setDraft("");
		setSaid(blockedLine(result.unwrap()));
		onBlocked();
	}

	return (
		<form className="flex flex-col gap-2" onSubmit={block}>
			<div className="flex items-center gap-2">
				<label htmlFor="block-profile" className="sr-only">
					LinkedIn profile to block
				</label>
				<input
					id="block-profile"
					value={draft}
					onChange={(event) => setDraft(event.target.value)}
					placeholder="linkedin.com/in/jane-doe"
					className="h-8 min-w-0 flex-1 rounded-sm border border-hairline bg-canvas-elevated px-3 text-body-md text-ink focus-visible:outline-2 focus-visible:outline-link"
				/>
				<Button variant="ghost" type="submit" disabled={draft.trim() === ""}>
					Block
				</Button>
			</div>
			<Said said={said} />
		</form>
	);
}

// What blocking did, in a line:
//
//   1 blocked, nothing else                → "Blocked 1 profile."
//   2 blocked, 1 of them a lead            → "Blocked 2 profiles, and took 1 off your leads."
//   1 blocked, "acme.com" not a profile    → "Blocked 1 profile. Not a LinkedIn profile: acme.com"
export function blockedLine(result: BlockedAdded): string {
	const count = result.blocked.length;
	const profiles = count === 1 ? "1 profile" : `${count} profiles`;
	return `Blocked ${profiles}${tookOff(result.removedLeads)}.${notProfiles(result.rejected)}`;
}

function tookOff(leads: number): string {
	if (leads === 0) return "";
	return `, and took ${leads} off your leads`;
}

function notProfiles(rejected: string[]): string {
	if (rejected.length === 0) return "";
	return ` Not a LinkedIn profile: ${rejected.join(", ")}`;
}

function Said({ said }: { said: string | null }) {
	if (said === null) return null;
	return <p className="text-body-sm text-body">{said}</p>;
}

// The blocked profiles, the latest first, each with its × to unblock it.
function BlockedList({ loaded, onChanged }: { loaded: Loaded; onChanged: () => void }) {
	if (loaded.state === "loading") {
		return <Skeleton className="h-16 w-full" label="Reading your blocklist" />;
	}
	if (loaded.state === "failed") {
		return <p className="text-body-sm text-error">Could not read the blocklist: {loaded.error}</p>;
	}
	if (loaded.blocked.length === 0) {
		return <p className="text-body-sm text-mute">Nobody is blocked.</p>;
	}
	return (
		<ul className="divide-y divide-hairline-soft rounded-sm border border-hairline">
			{loaded.blocked.map((blocked) => (
				<BlockedRow key={blocked.id} blocked={blocked} onChanged={onChanged} />
			))}
		</ul>
	);
}

// "jane-doe   [×]": the profile by its handle, its full link on hover. A failure to unblock
// shows under it.
function BlockedRow({ blocked, onChanged }: { blocked: Blocked; onChanged: () => void }) {
	const [error, setError] = useState<string | null>(null);

	async function unblock() {
		const result = await safeAsync(() => desktop().unblock(blocked.linkedinUrl));
		if (result.errored()) return setError(result.error().message);
		onChanged();
	}

	return (
		<li className="px-3 py-2">
			<div className="flex items-center gap-2">
				<p title={blocked.linkedinUrl} className="min-w-0 flex-1 truncate text-body-md text-ink">
					<bdi>{handle(blocked.linkedinUrl)}</bdi>
				</p>
				<IconButton
					label="Unblock"
					hint="They can be added as a lead again"
					icon={<X aria-hidden="true" />}
					onClick={unblock}
				/>
			</div>
			<Said said={error} />
		</li>
	);
}

// A profile's handle, decoded, to show it by:
//
//   handle("https://www.linkedin.com/in/jane-doe")             → "jane-doe"
//   handle("https://www.linkedin.com/in/%D8%B3%D8%A7%D8%B1%D8%A9") → "سارة"
//   handle("https://www.linkedin.com/in/%zz")                  → "%zz" (an escape that does not decode)
//   handle("https://www.linkedin.com/")                        → the link itself
export function handle(url: string): string {
	const slug = url.split("/in/").at(1);
	if (slug === undefined || slug === "") return url;
	const decoded = safe(() => decodeURIComponent(slug));
	if (decoded.errored()) return slug;
	return decoded.unwrap();
}
