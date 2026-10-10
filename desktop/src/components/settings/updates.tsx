import { Button, Skeleton } from "@xsocial/ui";
import { useState } from "react";

import { api, attempt, type Status, type Update } from "@/api";
import { Unavailable } from "@/components/common/unavailable";
import { Card } from "@/components/settings/card";
import type { Loaded } from "@/hooks/command";

// Which version of Xsocial is running, and the newer release when one is out, to install with
// one click: the app downloads it, checks its signature, installs it and restarts into it
// (src-tauri/src/updates.rs). It looks by itself at launch and every six hours; "Check for
// updates" looks now. The user's data lives outside the app, so an update keeps it.
export function Updates({ status, onChanged }: { status: Loaded<Status>; onChanged: () => void }) {
	return (
		<Card
			title="Updates"
			help="Xsocial looks for a new version when it starts and every six hours. Updating keeps your leads, activity and settings."
		>
			<Body status={status} onChanged={onChanged} />
		</Card>
	);
}

function Body({ status, onChanged }: { status: Loaded<Status>; onChanged: () => void }) {
	if (status.state === "loading")
		return <Skeleton className="h-8 w-72" label="Loading the version" />;
	if (status.state === "failed") return <Unavailable what="the version" />;
	const { version, update } = status.data;
	return <Stage version={version} update={update} onChanged={onChanged} />;
}

// What to say, and offer, at each stage of updating.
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
	if (update.state === "available") {
		return <Available version={version} newer={update.version} />;
	}
	return <Check version={version} current={update.state === "current"} onChanged={onChanged} />;
}

function Line({ text }: { text: string }) {
	return <p className="text-body-md text-ink">{text}</p>;
}

// "Xsocial 1.2.0 is out; you have 1.1.0.   [Install and restart]". The button holds while the
// update downloads; on success the app restarts, and a failure shows as a toast and frees it.
function Available({ version, newer }: { version: string; newer: string }) {
	const [installing, setInstalling] = useState(false);

	async function install() {
		setInstalling(true);
		await attempt(api.installUpdate);
		setInstalling(false);
	}

	return (
		<div className="flex items-center gap-3">
			<p className="flex-1 text-body-md text-ink">
				Xsocial {newer} is out; you have {version}.
			</p>
			<Button variant="primary" disabled={installing} onClick={install}>
				Install and restart
			</Button>
		</div>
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
		await attempt(api.checkForUpdate);
		setChecking(false);
		onChanged();
	}

	return (
		<div className="flex items-center gap-3">
			<p className="flex-1 text-body-md text-ink">{versionLine(version, current)}</p>
			<Button variant="ghost" disabled={checking} onClick={check}>
				Check for updates
			</Button>
		</div>
	);
}

function versionLine(version: string, current: boolean): string {
	if (current) return `Xsocial ${version}, up to date.`;
	return `Xsocial ${version}`;
}
