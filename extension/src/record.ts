import { safeAsync } from "@xsocial/common";

import { connect, type Desktop } from "@/desktop";
import { type Engaged, engagedIn, isAction, sduiIdOf } from "@/engaged";
import { isNotifications, isProfileViews } from "@/linkedin";
import { log } from "@/log";
import { announceEngaged } from "@/messages";
import type { Captured } from "@/network";
import type { Notified } from "@/notifications";
import { notificationsRead, viewersRead } from "@/offscreen";
import { commentsIn, othersCommentsIn, reactionsIn, repliesToMineIn, shownComments } from "@/seen";
import type { Viewer } from "@/viewers";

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
//
// It also records what people did in answer to the user's comments, as LinkedIn's
// notifications page tells it (`recordResponses`), and completes the replies among them with
// the whole text their post's page shows (`completeReplies`); and the views of the user's
// profile by their leads, as LinkedIn's "Who's viewed your profile" page shows them
// (`recordViews`).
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

// Tells the app what was found, each in turn.
async function record(found: Engaged[]): Promise<void> {
	await inApp("record-failed", async (app) => {
		let changed = 0;
		for (const engaged of found) {
			const activities = await app.recordEngaged(engaged);
			// `changed`: the activities it changed; 0 for one already recorded, or no lead's.
			log("info", "recorded", { engaged: brief(engaged), changed: activities.length });
			changed += activities.length;
		}
		return changed;
	});
}

// The responses told to the app since the service worker started, by what each says (`toldAs`),
// so the notifications page, read again every few seconds as more of it loads (background.ts),
// sends the app only what is new. The app ignores what it has anyway: this only spares it the
// calls.
const told = new Set<string>();

// Records the responses to the user's comments that a page tells, on the comments they answer:
// LinkedIn's notifications page (notifications.ts), or the replies a post's page shows under
// the user's comments (seen.ts, `repliesToMineIn`); any other page or request is passed over at
// once. The app finds each comment by its URN, else by its words, and records one only the
// notification tells of as an engagement too; a reply it has cut short it completes, and one
// missing it adds (src-tauri/src/state.rs, `record_response`).
export async function recordResponses(request: Captured): Promise<void> {
	const reading = await safeAsync(() => responsesIn(request));
	if (reading.errored()) {
		return log("error", "responses-unread", { url: request.url, message: reading.error().message });
	}
	const read = reading.unwrap();
	const fresh = read.filter((notified) => !told.has(toldAs(notified)));
	if (read.length === 0) return;
	log("debug", "responses-read", { url: request.url, read: read.length, fresh: fresh.length });
	if (fresh.length === 0) return;
	await inApp("record-response-failed", async (app) => {
		let changed = 0;
		for (const notified of fresh) {
			const activities = await app.recordResponse(notified);
			told.add(toldAs(notified));
			log("info", "response-recorded", { notified: said(notified), changed: activities.length });
			changed += activities.length;
		}
		return changed;
	});
}

// The responses to the user's comments a page tells: all its notifications tell, on LinkedIn's
// notifications page, read in the offscreen document, as the service worker has no DOM
// (offscreen.ts); the replies under the user's comments, on any other page.
async function responsesIn(request: Captured): Promise<Notified[]> {
	if (request.kind !== "page" || request.responseBody === null) return [];
	if (isNotifications(request.url)) {
		return notificationsRead(request.responseBody, request.finishedAt);
	}
	return repliesToMineIn(request);
}

// Completes the replies to the user's comments that the app has from LinkedIn's notifications,
// perhaps cut short or on one line, with the whole text a post's page shows them with
// (seen.ts, `othersCommentsIn`); any other request is passed over at once. The page does not
// say which comment a reply answers, so it tells every comment of others it shows, and the app
// completes only those it has.
export async function completeReplies(request: Captured): Promise<void> {
	const shown = othersCommentsIn(request);
	if (shown.length === 0) return;
	log("debug", "others-comments-read", { url: request.url, shown: shown.length });
	await inApp("complete-replies-failed", async (app) => {
		const activities = await app.completeReplies(shown);
		log("info", "replies-completed", { url: request.url, changed: activities.length });
		return activities.length;
	});
}

// The viewers told to the app since the service worker started, by profile and how LinkedIn
// rounded their time, so the profile-views page, read again as it changes, sends only what is
// new: a view read as "3d" then "4d" is sent again, and the app knows it as the same view.
const toldViewers = new Set<string>();

// Records the views of the user's profile that LinkedIn's "Who's viewed your profile" page
// shows (viewers.ts, read in the offscreen document, as the service worker has no DOM), by the
// leads among the viewers; any other page or request is passed over at once. The app passes
// over viewers who are not leads, and a view it has (`record_profile_views`).
export async function recordViews(request: Captured): Promise<void> {
	const body = request.responseBody;
	if (request.kind !== "page" || body === null || !isProfileViews(request.url)) return;
	const reading = await safeAsync(() => viewersRead(body, request.finishedAt));
	if (reading.errored()) {
		return log("error", "viewers-unread", { url: request.url, message: reading.error().message });
	}
	const read = reading.unwrap();
	const toldAs = (viewer: Viewer) =>
		`${viewer.profile} ${Math.round((request.finishedAt - viewer.viewedAt) / viewer.precision)}`;
	const fresh = read.filter((viewer) => !toldViewers.has(toldAs(viewer)));
	log("debug", "viewers-read", { url: request.url, read: read.length, fresh: fresh.length });
	if (fresh.length === 0) return;
	await inApp("record-views-failed", async (app) => {
		const leads = await app.recordProfileViews(fresh);
		for (const viewer of fresh) toldViewers.add(toldAs(viewer));
		log("info", "views-recorded", {
			leads: leads.map(({ lead }) => lead.name ?? lead.linkedinUrl),
		});
		return leads.length;
	});
}

// What a notification says, without its time, which LinkedIn rounds ("1d") and so moves from
// one read to the next.
function toldAs({ commentUrn, response, by }: Notified): string {
	return JSON.stringify({ commentUrn, response, by: by.name });
}

// One notification in a line of the log:
//   "Ahmed Nagib reaction like on urn:li:comment:(ugcPost:7516…,7516…)"
//   "Ahmed Nagib reply "Ahmed Ghait Thanks! It was planned from the start, based on…" on …"
function said({ commentUrn, response, by }: Notified): string {
	if (response.part === "reaction") {
		return `${by.name} reaction ${response.reaction ?? "unnamed"} on ${commentUrn}`;
	}
	return `${by.name} reply "${clipped(response.text)}" on ${commentUrn}`;
}

// Runs `work` on a connection to the app opened for it alone, and tells an open panel when an
// activity changed (`work` resolves with how many). Asks nothing of an app that does not work
// with this extension's version, as the panel does (panel/connection.ts), and says so. Failures
// are only logged, as `failure`: there is no window here to show them in, and the panel shows
// each activity as the app has it when it is opened.
async function inApp(failure: string, work: (app: Desktop) => Promise<number>): Promise<void> {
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
		return work(app);
	});
	app.close();
	const error = changed.error();
	if (error) return log("error", failure, { message: error.message });
	if (changed.unwrap() > 0) await announceEngaged();
}
