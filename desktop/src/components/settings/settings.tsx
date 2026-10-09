import { type FormEvent, useState } from "react";

import { api, attempt, type Connection, type Status } from "@/api";
import { Button } from "@/components/common/button";
import { Page } from "@/components/common/page";
import { Skeleton } from "@/components/common/skeleton";
import { Unavailable } from "@/components/common/unavailable";
import { type Loaded, useCommand } from "@/hooks/command";

// The Settings screen: the Apify token, starting at login, and connecting Claude.
export function Settings({ status, onChanged }: { status: Loaded<Status>; onChanged: () => void }) {
	return (
		<Page eyebrow="Preferences" title="Settings">
			<Preferences status={status} onChanged={onChanged} />
			<ConnectClaude />
		</Page>
	);
}

function Preferences({ status, onChanged }: { status: Loaded<Status>; onChanged: () => void }) {
	if (status.state === "loading") {
		return <Skeleton className="h-40 w-full rounded-md" label="Loading settings" />;
	}
	if (status.state === "failed") return <Unavailable what="the settings" />;
	return (
		<>
			<ApifyToken hint={status.data.apifyTokenHint} onChanged={onChanged} />
			<LaunchAtLogin enabled={status.data.launchAtLogin} onChanged={onChanged} />
		</>
	);
}

// A settings section: a hairline card with a label and a line of help under it.
function Card({
	title,
	help,
	children,
}: {
	title: string;
	help: string;
	children: React.ReactNode;
}) {
	return (
		<section className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-5">
			<div>
				<h2 className="text-label-sm text-ink">{title}</h2>
				<p className="mt-1 text-body-sm text-mute">{help}</p>
			</div>
			{children}
		</section>
	);
}

// The Apify token the runs use. A saved token shows only its ends ("apify_api_4b…NoP6", worked
// out natively: the full token never reaches the window) with an Edit button; the field shows
// while editing, or straight away when no token is saved yet.
function ApifyToken({ hint, onChanged }: { hint: string | null; onChanged: () => void }) {
	const [editing, setEditing] = useState(false);
	return (
		<Card
			title="Apify API token"
			help="From console.apify.com, under Settings, then API & Integrations. Runs are billed to that account, about $2 per 1,000 activities collected."
		>
			<TokenBody
				hint={hint}
				editing={editing}
				onEdit={() => setEditing(true)}
				onDone={() => {
					setEditing(false);
					onChanged();
				}}
			/>
		</Card>
	);
}

function TokenBody({
	hint,
	editing,
	onEdit,
	onDone,
}: {
	hint: string | null;
	editing: boolean;
	onEdit: () => void;
	onDone: () => void;
}) {
	if (hint === null) return <TokenForm onSaved={onDone} onCancel={null} />;
	if (editing) return <TokenForm onSaved={onDone} onCancel={onDone} />;
	return (
		<div className="flex items-center gap-3">
			<code className="flex-1 rounded-sm bg-hairline-soft px-3 py-1.5 font-mono text-body-md text-ink">
				{hint}
			</code>
			<Button variant="ghost" onClick={onEdit}>
				Edit
			</Button>
		</div>
	);
}

// The field for a new token. `onCancel` is null when there is no saved token to go back to.
function TokenForm({ onSaved, onCancel }: { onSaved: () => void; onCancel: (() => void) | null }) {
	const [token, setToken] = useState("");

	async function save(event: FormEvent) {
		event.preventDefault();
		if (await attempt(() => api.setApifyToken(token))) onSaved();
	}

	return (
		<form onSubmit={save} className="flex gap-3">
			<input
				aria-label="Apify API token"
				type="password"
				autoComplete="off"
				value={token}
				onChange={(event) => setToken(event.currentTarget.value)}
				placeholder="apify_api_4bWnbAWuXzYqZfC1aBcD2eFgH3iJkL5mNoP6"
				className="h-8 flex-1 rounded-sm border border-hairline bg-canvas-elevated px-3 font-mono text-body-md text-ink placeholder:text-faint"
			/>
			<Button variant="primary" type="submit" disabled={token.trim() === ""}>
				Save
			</Button>
			<CancelButton onCancel={onCancel} />
		</form>
	);
}

function CancelButton({ onCancel }: { onCancel: (() => void) | null }) {
	if (onCancel === null) return null;
	return (
		<Button variant="ghost" onClick={onCancel}>
			Cancel
		</Button>
	);
}

// Whether the app starts, in the menu bar, when the user logs in, so the scheduled runs happen
// without opening it.
function LaunchAtLogin({ enabled, onChanged }: { enabled: boolean; onChanged: () => void }) {
	async function toggle() {
		await attempt(() => api.setLaunchAtLogin(!enabled));
		onChanged();
	}

	return (
		<div className="flex items-start gap-3 rounded-md border border-hairline bg-canvas-elevated p-5">
			<input
				id="launch-at-login"
				type="checkbox"
				checked={enabled}
				onChange={toggle}
				className="mt-1 size-4 accent-primary"
			/>
			<div>
				<label htmlFor="launch-at-login" className="text-label-sm text-ink">
					Start at login
				</label>
				<p className="text-body-sm text-mute">
					Runs in the menu bar so the 8am and 1pm runs happen with the window closed. A run missed
					while the computer was asleep or off happens as soon as it is back.
				</p>
			</div>
		</div>
	);
}

// How to give Claude access to the app over MCP: a command for Claude Code, and a config entry
// for Claude Desktop's chat and Cowork. Both work while the app is running.
function ConnectClaude() {
	const [connection] = useCommand(api.mcpConnection);
	return (
		<Card
			title="Connect Claude"
			help="Lets Claude see your leads, activity and runs, and act on them (add leads, run now, change settings) while Xsocial is running."
		>
			<ConnectionBody connection={connection} />
		</Card>
	);
}

function ConnectionBody({ connection }: { connection: Loaded<Connection> }) {
	if (connection.state === "loading") return <Skeleton className="h-24 w-full" />;
	if (connection.state === "failed") return <Unavailable what="the connection details" />;
	const { claudeCode, claudeDesktop, token } = connection.data;
	return (
		<div className="flex flex-col gap-4">
			<Snippet
				label="Claude Code: run in a terminal"
				shown={claudeCode.replace(token, masked(token))}
				copied={claudeCode}
			/>
			<Snippet
				label="Claude Desktop (chat and Cowork): add to Settings, Developer, Edit Config, then restart Claude"
				shown={claudeDesktop}
				copied={claudeDesktop}
			/>
		</div>
	);
}

// A token on screen: its prefix and last four characters, "xsocial_…1f2e". Copying takes it in
// full.
function masked(token: string): string {
	return `xsocial_…${token.slice(-4)}`;
}

// A block of text to copy: `shown` on screen (secrets masked), `copied` to the clipboard.
function Snippet({ label, shown, copied }: { label: string; shown: string; copied: string }) {
	const [done, setDone] = useState(false);

	async function copy() {
		if (await attempt(() => navigator.clipboard.writeText(copied))) setDone(true);
		setTimeout(() => setDone(false), 2000);
	}

	const action = done ? "Copied" : "Copy";
	return (
		<div className="flex flex-col gap-2">
			<p className="text-body-sm text-body">{label}</p>
			<div className="flex items-start gap-3">
				<pre className="flex-1 overflow-x-auto whitespace-pre-wrap break-all rounded-sm bg-hairline-soft px-3 py-2 font-mono text-body-sm text-ink">
					{shown}
				</pre>
				<Button variant="ghost" onClick={copy}>
					{action}
				</Button>
			</div>
		</div>
	);
}
