import { type FormEvent, useState } from "react";

import { api, attempt, type Status } from "@/api";
import { Button } from "@/components/common/button";
import { Notice } from "@/components/common/notice";
import { Page } from "@/components/common/page";
import { Skeleton } from "@/components/common/skeleton";
import type { Loaded } from "@/hooks/command";

// The Settings screen: the Apify token, and starting at login.
export function Settings({ status, onChanged }: { status: Loaded<Status>; onChanged: () => void }) {
	if (status.state === "loading") {
		return (
			<Page eyebrow="Preferences" title="Settings">
				<Skeleton className="h-40 w-full rounded-md" label="Loading settings" />
			</Page>
		);
	}
	if (status.state === "failed") {
		return (
			<Page eyebrow="Preferences" title="Settings">
				<Notice tone="warning" title="Could not load the settings">
					{status.error}
				</Notice>
			</Page>
		);
	}
	return (
		<Page eyebrow="Preferences" title="Settings">
			<TokenForm hasToken={status.data.hasToken} onChanged={onChanged} />
			<LaunchAtLogin enabled={status.data.launchAtLogin} onChanged={onChanged} />
		</Page>
	);
}

// The Apify API token the monitor runs actors with. Never shown back: a saved token is only
// reported as saved, and typing a new one replaces it.
function TokenForm({ hasToken, onChanged }: { hasToken: boolean; onChanged: () => void }) {
	const [token, setToken] = useState("");
	const [message, setMessage] = useState<string | null>(null);

	async function save(event: FormEvent) {
		event.preventDefault();
		const error = await attempt(() => api.setApifyToken(token));
		setMessage(error ?? "Saved.");
		setToken("");
		onChanged();
	}

	return (
		<form
			onSubmit={save}
			className="flex flex-col gap-3 rounded-md border border-hairline bg-canvas-elevated p-5"
		>
			<label htmlFor="token" className="text-label-sm text-ink">
				Apify API token
			</label>
			<p className="text-body-sm text-mute">
				From console.apify.com, under Settings, then API &amp; Integrations. Runs are billed to that
				account, about $2 per 1,000 activities collected.
			</p>
			<div className="flex gap-3">
				<input
					id="token"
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
			</div>
			<TokenState hasToken={hasToken} message={message} />
		</form>
	);
}

function TokenState({ hasToken, message }: { hasToken: boolean; message: string | null }) {
	if (message !== null) return <p className="text-body-sm text-body">{message}</p>;
	if (hasToken) return <p className="text-body-sm text-link">A token is saved.</p>;
	return <p className="text-body-sm text-warning-deep">No token yet: the monitor cannot run.</p>;
}

// Whether the app starts, in the tray, when the user logs in, so the 8am and 1pm runs happen
// without opening it.
function LaunchAtLogin({ enabled, onChanged }: { enabled: boolean; onChanged: () => void }) {
	const [error, setError] = useState<string | null>(null);

	async function toggle() {
		setError(await attempt(() => api.setLaunchAtLogin(!enabled)));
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
				<LaunchError error={error} />
			</div>
		</div>
	);
}

function LaunchError({ error }: { error: string | null }) {
	if (error === null) return null;
	return <p className="mt-1 text-body-sm text-error">{error}</p>;
}
