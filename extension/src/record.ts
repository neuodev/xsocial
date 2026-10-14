import { safeAsync } from "@xsocial/common";

import { connect } from "@/desktop";
import { type Engaged, engagedIn, isAction, sduiIdOf } from "@/engaged";
import { log } from "@/log";
import { announceEngaged } from "@/messages";
import type { Captured } from "@/network";
import { commentsIn, reactionsIn, shownComments } from "@/seen";

// Records as engagements what the user did on their leads' posts and comments, as the service
// worker sees it in LinkedIn's requests, in two ways that back each other up:
//
// - live (engaged.ts): the request of a reaction, comment or repost as the user makes it;
// - backfilled (seen.ts): the reaction each post LinkedIn shows says the user gave it, as the
//   page or the feed loads, and the user's own comments a post's page shows, so what the live
//   reader missed is recorded the next time the post is seen, and a reaction taken back is
//   taken back.
//
// Called with every request LinkedIn tabs make; most carry neither and are passed over at once.
// The app ignores what it has already (the same reaction standing, no reaction to take back, a
// comment it has by URN or by its words), so seeing a post again changes nothing.
export async function recordEngaged(request: Captured): Promise<void> {
	const live = engagedIn(request);
	const reactions = reactionsIn(request);
	const comments = commentsIn(request);
	if (live !== null) log("info", "engaged-read", { url: request.url, ...live });
	if (live === null) unread(request);
	if (reactions.length > 0) {
		log("info", "reactions-seen", { url: request.url, seen: reactions.map(brief) });
	}
	if (comments.length > 0) {
		log("info", "comments-seen", { url: request.url, seen: comments.map(brief) });
	}
	const shown = shownComments(request);
	if (shown !== null) {
		log("debug", "comments-read", { url: request.url, shown, mine: comments.length });
	}
	const found = [...(live === null ? [] : [live]), ...reactions, ...comments];
	if (found.length > 0) await record(found);
}

// How much of an unread action's body to log: all of it, as the part that changed may be
// anywhere in it (a comment's text comes last, after 10,000 characters of bindings), short of a
// body far larger than any action's.
const UNREAD_BODY = 50_000;

// Logs an action LinkedIn accepted that the live reader could not read, with what was sent,
// so a shape LinkedIn changed shows in the log rather than being missed in silence. Any other
// request passes.
function unread(request: Captured): void {
	const sduiId = sduiIdOf(request.url);
	if (sduiId === null || !isAction(sduiId)) return;
	if (request.status < 200 || request.status >= 300) return;
	log("warn", "action-unread", {
		sduiId,
		requestBody: request.requestBody?.slice(0, UNREAD_BODY) ?? null,
	});
}

// One engagement in a line of the log: "7515701586623561729 reaction insightful".
//   "7514376744083030019 comment "Use branch protection or merge rules in GitHub: e.g., requi…""
function brief({ linkedinId, made }: Engaged): string {
	if (made.part === "reaction") return `${linkedinId} reaction ${made.reaction}`;
	if (made.part === "comment") return `${linkedinId} comment "${clipped(made.text)}"`;
	return `${linkedinId} ${made.part}`;
}

// The start of a comment, enough to tell it in the log.
function clipped(text: string): string {
	const BRIEF = 60;
	if (text.length <= BRIEF) return text;
	return `${text.slice(0, BRIEF)}…`;
}

// Tells the app through a connection opened for this alone, and an open panel when an activity
// changed. Asks nothing of an app that does not work with this extension's version, as the
// panel does (panel/connection.ts), and says so. Failures are only logged: there is no window
// here to show them in, and the panel shows each activity's engagements as the app has them
// when it is opened.
async function record(found: Engaged[]): Promise<void> {
	const app = connect();
	const changed = await safeAsync(async () => {
		const versions = await app.checkVersion();
		if (!versions.current) {
			log("warn", "app-version-mismatch", {
				bundled: versions.bundled,
				installed: versions.installed,
			});
			return 0;
		}
		let changed = 0;
		for (const engaged of found) {
			const activities = await app.recordEngaged(engaged);
			// `changed`: the activities it changed; 0 for one already recorded, or no lead's.
			log("info", "recorded", { engaged: brief(engaged), changed: activities.length });
			changed += activities.length;
		}
		return changed;
	});
	app.close();
	const error = changed.error();
	if (error) return log("error", "record-failed", { message: error.message });
	if (changed.unwrap() > 0) await announceEngaged();
}
