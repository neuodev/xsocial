import { safe } from "@xsocial/common";

import { connect, type Desktop } from "@/desktop";
import type { Blocked } from "@/panel/views/host";
import { updateAdvice } from "@/versions";

export type { Blocked };

// The panel's one connection to the desktop app, opened on first use and opened again after
// it closed (the app quit and was started again), so "Try again" works without reopening the
// panel.
let connection: Desktop | null = null;

export function desktop(): Desktop {
	if (!connection || connection.closed()) connection = connect();
	return connection;
}

/**
 * What stops the panel from using the app, or null when nothing does: it could not be reached,
 * or it does not work with this extension's version (an extension the app was not built with
 * may misread its answers), with how to update (versions.ts).
 */
export async function blocked(): Promise<Blocked | null> {
	const versions = await safe(() => desktop().checkVersion());
	if (versions.errored()) return { state: "failed", error: versions.error().message };
	if (!versions.unwrap().current) {
		return { state: "outdated", advice: updateAdvice(versions.unwrap()) };
	}
	return null;
}
