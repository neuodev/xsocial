import { safeAsync } from "@xsocial/common";

import { connect, type Desktop, type Versions } from "@/desktop";

// The panel's one connection to the desktop app, opened on first use and opened again after
// it closed (the app quit and was started again), so "Try again" works without reopening the
// panel.
let connection: Desktop | null = null;

export function desktop(): Desktop {
	if (!connection || connection.closed()) connection = connect();
	return connection;
}

// Why the panel cannot ask the app anything: it could not be reached, or it does not work with
// this extension's version (an extension the app was not built with may misread its answers).
export type Blocked =
	| { state: "failed"; error: string }
	| { state: "outdated"; versions: Versions };

// What stops the panel from using the app, or null when nothing does.
export async function blocked(): Promise<Blocked | null> {
	const versions = await safeAsync(() => desktop().checkVersion());
	if (versions.errored()) return { state: "failed", error: versions.error().message };
	if (!versions.unwrap().current) return { state: "outdated", versions: versions.unwrap() };
	return null;
}
