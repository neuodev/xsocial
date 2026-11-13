import { Button, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { api, type Status, toastFailure, type Update } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Block, Group, Row } from "@/components/settings/card";
import type { Loaded } from "@/hooks/command";

// Which version of Xsocial is running, and where a newer one stands. The app updates itself
// (src-tauri/src/updates.rs): it looks at launch and every hour, downloads a newer release,
// checks its signature, and installs it the next time it is idle, restarting into it. "Check for
// updates" looks now; "Restart now" (also in the top bar) installs a downloaded one at once. The
// user's data lives outside the app, so an update keeps it.
//
//   Updates
//   Xsocial updates itself: it downloads each new version and installs it when you are not …
//   ┌──────────────────────────────────────────────────────────────┐
//   │ Version                                   (Check for updates) │
//   │ Xsocial 1.1.0, up to date.                                    │
//   └──────────────────────────────────────────────────────────────┘
export function Updates({ status, onChanged }: { status: Loaded<Status>; onChanged: () => void }) {
	return (
		<Group
			title="Updates"
			help="Xsocial updates itself: it downloads each new version and installs it when you are not using it. Updating keeps your leads, activity and settings."
		>
			<Body status={status} onChanged={onChanged} />
		</Group>
	);
}

function Body({ status, onChanged }: { status: Loaded<Status>; onChanged: () => void }) {
	if (status.state === "loading") {
		return (
			<Row label="Version">
				<Skeleton className="h-8 w-36" label="Loading the version" />
			</Row>
		);
	}
	if (status.state === "failed") {
		return (
			<Block>
				<Unavailable what="the version" />
			</Block>
		);
	}
	const { version, update } = status.data;
	return <Stage version={version} update={update} onChanged={onChanged} />;
}

// What to say, and offer, at each stage of updating: a row, the stage under its name and its
// button, if any, on the right.
function Stage({
	version,
	update,
	onChanged,
}: {
	version: string;
	update: Update;
	onChanged: () => void;
}) {
	if (update.state === "off") {
		return <Line text={`Xsocial ${version}. This development copy does not update itself.`} />;
	}
	if (update.state === "installing") {
		return <Line text={`Installing Xsocial ${update.version}. It restarts when it is done.`} />;
	}
	if (update.state === "downloading") {
		return <Line text={`Downloading Xsocial ${update.version}; you have ${version}.`} />;
	}
	if (update.state === "ready") return <Ready version={version} newer={update.version} />;
	return <Check version={version} current={update.state === "current"} onChanged={onChanged} />;
}

// The version row with nothing to press.
function Line({ text }: { text: string }) {
	return (
		<Row label="Version" help={text}>
			{null}
		</Row>
	);
}

// "Xsocial 1.2.0 is ready; you have 1.1.0. It installs itself when you are not using Xsocial.
// [Restart now]". The button holds while it installs; on success the app restarts, and a failure
// shows as a toast and frees it.
function Ready({ version, newer }: { version: string; newer: string }) {
	const [installing, setInstalling] = useState(false);

	async function install() {
		setInstalling(true);
		await toastFailure(api.installUpdate());
		setInstalling(false);
	}

	return (
		<Row
			label="Version"
			help={`Xsocial ${newer} is ready; you have ${version}. It installs itself when you are not using Xsocial.`}
		>
			<Button variant="primary" disabled={installing} onClick={install}>
				Restart now
			</Button>
		</Row>
	);
}

// "Xsocial 1.1.0, up to date.   [Check for updates]", or just the version before the first check
// has answered (offline at launch).
function Check({
	version,
	current,
	onChanged,
}: {
	version: string;
	current: boolean;
	onChanged: () => void;
}) {
	const [checking, setChecking] = useState(false);

	async function check() {
		setChecking(true);
		await toastFailure(api.checkForUpdate());
		setChecking(false);
		onChanged();
	}

	return (
		<Row label="Version" help={versionLine(version, current)}>
			<Button variant="ghost" disabled={checking} onClick={check}>
				Check for updates
			</Button>
		</Row>
	);
}

function versionLine(version: string, current: boolean): string {
	if (current) return `Xsocial ${version}, up to date.`;
	return `Xsocial ${version}`;
}
