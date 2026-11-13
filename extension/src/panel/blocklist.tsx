import { safe } from "@xsocial/common";
import { Button, IconButton, Skeleton, toast } from "@xsocial/ui";
import { X } from "lucide-react";
import {
	type FormEvent,
	startTransition,
	useCallback,
	useEffect,
	useOptimistic,
	useState,
} from "react";

import type { Blocked, BlockedAdded } from "@/desktop";
import { desktop } from "@/panel/connection";

/** The blocklist as last read from the app, or why it could not be. */
type Loaded =
	| { state: "loading" }
	| {
			state: "ready";
			/** The blocked profiles, the latest first. */
			blocked: Blocked[];
	  }
	| {
			state: "failed";
			/** Why the app could not be read: "The Xsocial app closed the connection." */
			error: string;
	  };

/** Reads the blocklist from the app, and again on `reload`: `[loaded, reload]`. */
function useBlocklist(): [Loaded, () => Promise<void>] {
	const [loaded, setLoaded] = useState<Loaded>({ state: "loading" });

	/** Reads the blocklist, the list shown or why it could not be read. */
	const reload = useCallback(async () => {
		const read = await safe(() => desktop().listBlocklist());
		if (read.errored()) setLoaded({ state: "failed", error: read.error().message });
		else setLoaded({ state: "ready", blocked: read.unwrap() });
	}, []);

	useEffect(() => {
		void reload();
	}, [reload]);

	return [loaded, reload];
}

/**
 * The profiles never to be added as leads: kept by the desktop app, so adding one is refused
 * wherever it comes from (this panel, adding as you visit, Claude, the app's window). Profiles go
 * in as links, several at once if pasted; each listed one can be taken off again.
 *
 * Blocking waits on the app, as its line says what the app made of each profile. Unblocking is
 * optimistic: the profile leaves the list at once, held until the list is read again, which
 * lists it again if the app refused (a toast says why).
 */
export function Blocklist() {
	const [read, reload] = useBlocklist();

	/** The list as shown: as read, but the profiles being unblocked. */
	const [loaded, hide] = useOptimistic(read, withoutBlocked);

	/** Takes `url` off the list at once, unblocks it, then holds that until the list is read again. */
	function unblock(url: string) {
		startTransition(async () => {
			hide(url);
			const result = await safe(() => desktop().unblock(url));
			if (result.errored()) toast(result.error().message);
			await reload();
		});
	}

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
			<BlockedList loaded={loaded} onUnblock={unblock} />
		</div>
	);
}

/**
 * Blocks the profiles typed or pasted, one per line or separated by spaces or commas, and says
 * what came of it.
 */
function BlockForm({ onBlocked }: { onBlocked: () => void }) {
	const [draft, setDraft] = useState("");

	/** The line saying what came of the last block, or why it failed; none before the first. */
	const [said, setSaid] = useState<string | null>(null);

	/**
	 * Blocks each profile typed, then empties the field and says what the app made of them; a
	 * failure keeps what was typed and says why.
	 *
	 *   "jane-doe, omar\nacme.com" → ["jane-doe", "omar", "acme.com"]
	 */
	async function block(event: FormEvent) {
		event.preventDefault();
		const profiles = draft.split(/[\s,]+/).filter((entry) => entry.length > 0);
		if (profiles.length === 0) return;
		const result = await safe(() => desktop().block(profiles));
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

/**
 * What blocking did, in a line:
 *
 *   1 blocked, nothing else                → "Blocked 1 profile."
 *   2 blocked, 1 of them a lead            → "Blocked 2 profiles, and took 1 off your leads."
 *   1 blocked, "acme.com" not a profile    → "Blocked 1 profile. Not a LinkedIn profile: acme.com"
 */
export function blockedLine(result: BlockedAdded): string {
	const count = result.blocked.length;
	const profiles = count === 1 ? "1 profile" : `${count} profiles`;
	return `Blocked ${profiles}${tookOff(result.removedLeads)}.${notProfiles(result.rejected)}`;
}

/**
 * The leads blocking took off, as the line's tail; nothing for none.
 *
 *   0 → ""
 *   1 → ", and took 1 off your leads"
 */
function tookOff(leads: number): string {
	if (leads === 0) return "";
	return `, and took ${leads} off your leads`;
}

/**
 * What was not a profile, as a sentence after the line; nothing for none.
 *
 *   []                → ""
 *   ["acme.com", "x"] → " Not a LinkedIn profile: acme.com, x"
 */
function notProfiles(rejected: string[]): string {
	if (rejected.length === 0) return "";
	return ` Not a LinkedIn profile: ${rejected.join(", ")}`;
}

/** The line saying what came of blocking, under the field; nothing before the first. */
function Said({ said }: { said: string | null }) {
	if (said === null) return null;
	return <p className="text-body-sm text-body">{said}</p>;
}

/**
 * The blocklist but the profile `unblocked`; still loading or failed, as it is.
 *
 *   [jane-doe, omar] without jane-doe → [omar]
 */
function withoutBlocked(loaded: Loaded, unblocked: string): Loaded {
	if (loaded.state !== "ready") return loaded;
	const blocked = loaded.blocked.filter((each) => each.linkedinUrl !== unblocked);
	return { state: "ready", blocked };
}

/** The blocked profiles, the latest first, each with its × to unblock it. */
function BlockedList({ loaded, onUnblock }: { loaded: Loaded; onUnblock: (url: string) => void }) {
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
				<BlockedRow key={blocked.id} blocked={blocked} onUnblock={onUnblock} />
			))}
		</ul>
	);
}

/** "jane-doe   [×]": the profile by its handle, its full link on hover. */
function BlockedRow({
	blocked,
	onUnblock,
}: {
	blocked: Blocked;
	onUnblock: (url: string) => void;
}) {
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
					onClick={() => onUnblock(blocked.linkedinUrl)}
				/>
			</div>
		</li>
	);
}

/**
 * A profile's handle, decoded, to show it by:
 *
 *   handle("https://www.linkedin.com/in/jane-doe")             → "jane-doe"
 *   handle("https://www.linkedin.com/in/%D8%B3%D8%A7%D8%B1%D8%A9") → "سارة"
 *   handle("https://www.linkedin.com/in/%zz")                  → "%zz" (an escape that does not decode)
 *   handle("https://www.linkedin.com/")                        → the link itself
 */
export function handle(url: string): string {
	const slug = url.split("/in/").at(1);
	if (slug === undefined || slug === "") return url;
	const decoded = safe(() => decodeURIComponent(slug));
	if (decoded.errored()) return slug;
	return decoded.unwrap();
}
