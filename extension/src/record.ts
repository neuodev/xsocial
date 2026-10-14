import { safeAsync } from "@xsocial/common";

import { connect } from "@/desktop";
import { type Engaged, engagedIn } from "@/engaged";
import { announceEngaged } from "@/messages";
import type { Captured } from "@/network";

// Records as an engagement what the user made by hand on a lead's post or comment, as the
// service worker sees it in LinkedIn's requests (engaged.ts): a reaction, a comment or a repost.
// Called with every request LinkedIn tabs make; all but the user's actions are passed over at
// once.
export async function recordEngaged(request: Captured): Promise<void> {
	const engaged = engagedIn(request);
	if (engaged) await record(engaged);
}

// Tells the app through a connection opened for this alone, and an open panel when an activity
// changed. Asks nothing of an app that does not work with this extension's version, as the
// panel does (panel/connection.ts). Failures are only logged: there is no window here to show
// them in, and the panel shows each activity's engagements as the app has them when it is opened.
async function record(engaged: Engaged): Promise<void> {
	const app = connect();
	const changed = await safeAsync(async () => {
		if (!(await app.checkVersion()).current) return 0;
		return (await app.recordEngaged(engaged)).length;
	});
	app.close();
	const error = changed.error();
	if (error) return console.warn(`Could not record ${engaged.made.part}:`, error.message);
	console.debug(`Recorded ${engaged.made.part} on ${engaged.linkedinId}: ${changed.unwrap()}`);
	if (changed.unwrap() > 0) await announceEngaged();
}
