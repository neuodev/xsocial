import { describe, expect, it } from "vitest";

import { accepted, engagedIn, madeCommentUrn, sduiIdOf } from "@/engaged";
import type { Captured } from "@/network";

// A like on a lead's post, as LinkedIn sent it from the post's page and answered it (recorded in
// Chrome, October 2026).
const LIKE_URL =
	"https://www.linkedin.com/flagship-web/rsc-action/actions/server-request?sduiid=com.linkedin.sdui.reactions.create&parentSpanId=OKp2hHethVE%3D";

function likeBody(reactionType: string): string {
	const payload = {
		threadUrn: {
			threadUrnActivityThreadUrn: {
				activityUrn: { activityId: "7515743575968473088" },
			},
		},
		reactionType,
		reactionSource: "Update",
	};
	const requestedArguments = {
		$type: "proto.sdui.actions.requests.RequestedArguments",
		requestedStateKeys: [],
		payload,
		requestMetadata: { $type: "proto.sdui.common.RequestMetadata" },
	};
	return JSON.stringify({
		requestId: "com.linkedin.sdui.reactions.create",
		serverRequest: {
			requestId: "com.linkedin.sdui.reactions.create",
			requestedArguments,
			isApfcEnabled: false,
			isStreaming: false,
			rumPageKey: "",
		},
		states: [],
		requestedArguments,
		screenId: "com.linkedin.sdui.flagshipnav.feed.UpdateDetail",
		knownTemplateIds: [],
	});
}

const LIKE_ANSWER = [
	"1:[]",
	'0:{"states":[],"response":{"$type":"proto.sdui.responses.ServerRequestResponse","errors":[],"isRetryable":false,"completionAction":{"actions":[{"$type":"proto.sdui.actions.core.CommitStates","value":{"keys":[{"key":{"value":{"$case":"id","id":"reactionState-urn:li:activity:7515743575968473088"}}}]}}],"sduiTrackingProvenance":{"version":"0.2.359"}}},"frontendContext":{"$type":"proto.frontendinfra.ResponseContext","templates":[],"sduiVersion":"0.2.359"},"treeId":"AAZdylko+qBtMUGohFJM7A=="}',
	"",
].join("\n");

function captured(overrides: Partial<Captured>): Captured {
	return {
		kind: "request",
		method: "POST",
		url: LIKE_URL,
		status: 200,
		requestBody: likeBody("ReactionType_LIKE"),
		responseBody: LIKE_ANSWER,
		startedAt: 1,
		finishedAt: 2,
		...overrides,
	};
}

describe("engagedIn", () => {
	// As the user reacted with Support to Ammar's post, which LinkedIn named by its share
	// (Downloads/xsocial-logs-2026-10-14T17-23.jsonl), with no answer to read (webRequest).
	it("reads a reaction to a post named by its share", () => {
		const payload = {
			threadUrn: {
				threadUrnUgcPostThreadUrn: {
					userGeneratedContentPostUrn: { userGeneratedContentId: "7514314028903628801" },
				},
			},
			reactionType: "ReactionType_APPRECIATION",
			reactionSource: "Update",
		};
		const body = JSON.stringify({
			requestId: "com.linkedin.sdui.reactions.create",
			requestedArguments: { requestedStateKeys: [], payload },
		});

		expect(engagedIn(captured({ requestBody: body, responseBody: null }))).toEqual({
			kind: "post",
			linkedinId: "7514314028903628801",
			made: { part: "reaction", reaction: "support" },
		});
	});

	it("reads a like on a post", () => {
		expect(engagedIn(captured({}))).toEqual({
			kind: "post",
			linkedinId: "7515743575968473088",
			made: { part: "reaction", reaction: "like" },
		});
	});

	it("reads a reaction changed, and one taken back", () => {
		const changed = captured({
			url: LIKE_URL.replace("reactions.create", "reactions.update"),
		});
		const deleted = captured({
			url: LIKE_URL.replace("reactions.create", "reactions.delete"),
		});
		expect(engagedIn(changed)?.made).toEqual({
			part: "reaction",
			reaction: "like",
		});
		expect(engagedIn(deleted)).toEqual({
			kind: "post",
			linkedinId: "7515743575968473088",
			made: { part: "unreaction" },
		});
	});

	// As the page sends it from a comment's Like button (in the createComment answer below).
	it("ignores a reaction to a comment, which no proposal plans", () => {
		const onComment = JSON.stringify({
			requestedArguments: {
				payload: {
					threadUrn: {
						threadUrnCommentThreadUrn: {
							commentUrn: {
								commentId: "7516091798717480963",
								thread: "urn:li:activity:7515389700782817280",
							},
						},
					},
					reactionType: "ReactionType_LIKE",
					reactionSource: "Comment",
				},
			},
		});
		expect(engagedIn(captured({ requestBody: onComment }))).toBeNull();
	});

	it.each([
		["ReactionType_PRAISE", "celebrate"],
		["ReactionType_APPRECIATION", "support"],
		["ReactionType_EMPATHY", "love"],
		["ReactionType_INTEREST", "insightful"],
		["ReactionType_ENTERTAINMENT", "funny"],
	])("reads %s as %s", (linkedin, reaction) => {
		const request = captured({ requestBody: likeBody(linkedin) });
		expect(engagedIn(request)?.made).toEqual({ part: "reaction", reaction });
	});

	it("ignores a reaction LinkedIn has and the app does not name", () => {
		expect(engagedIn(captured({ requestBody: likeBody("ReactionType_NEW") }))).toBeNull();
	});

	it("ignores a like LinkedIn refused", () => {
		const refused = '1:[]\n0:{"response":{"errors":[{"message":"Too many requests"}]}}';
		expect(engagedIn(captured({ status: 500 }))).toBeNull();
		expect(engagedIn(captured({ responseBody: refused }))).toBeNull();
	});

	// Chrome did not keep the answer: the 200 alone says LinkedIn took it.
	it("reads a like whose answer is gone on its status, unless that status is an error", () => {
		expect(engagedIn(captured({ responseBody: null }))?.made).toEqual({
			part: "reaction",
			reaction: "like",
		});
		expect(engagedIn(captured({ responseBody: null, status: 500 }))).toBeNull();
	});

	it("ignores every other request", () => {
		const feed = "https://www.linkedin.com/voyager/api/feed/updates";
		const other = LIKE_URL.replace("reactions.create", "comments.list");
		expect(engagedIn(captured({ url: feed }))).toBeNull();
		expect(engagedIn(captured({ url: other }))).toBeNull();
		expect(engagedIn(captured({ method: "GET" }))).toBeNull();
	});

	it("ignores a like whose body is missing or no longer reads as expected", () => {
		expect(engagedIn(captured({ requestBody: null }))).toBeNull();
		expect(engagedIn(captured({ requestBody: "{not json" }))).toBeNull();
		expect(engagedIn(captured({ requestBody: '{"requestedArguments":{}}' }))).toBeNull();
	});
});

// A comment on a lead's post, as LinkedIn sends it (recorded in Chrome, October 2026): first the
// courtesy reminder, then createComment, which carries the comment box's state, and whose answer
// shows the comment made. A reply is the same createComment, on the comment's thread.
const BOX =
	"commentBoxText-CgsIgIDQ/KrHg8zQAQ-g9ttSiRoT3Yk_foya1y0pUQMU6rzkRxnlPw31KAii40FeedType_FEED_DETAIL";

const POST_THREAD = {
	threadUrnActivityThreadUrn: {
		activityUrn: { activityId: "7515389700782817280" },
	},
};

const COMMENT_THREAD = {
	threadUrnCommentThreadUrn: {
		commentUrn: {
			commentId: "7516091798717480963",
			thread: "urn:li:activity:7515389700782817280",
		},
	},
};

// createComment's answer, cut to the parts read: no errors, and the comment made, shown as
// `replaceableComment_…` after the reply box LinkedIn adds under it.
function commentAnswer(urn: string): string {
	const shown = (id: string) => ({
		componentKey: { $type: "proto.sdui.Key", value: { $case: "id", id } },
	});
	const actions = [
		{
			$type: "proto.sdui.actions.core.UpsertToCollection",
			value: { components: [shown(`replyBox-${urn}`)] },
		},
		{
			$type: "proto.sdui.actions.core.UpsertToCollection",
			value: { components: [shown(`replaceableComment_${urn}`)] },
		},
	];
	const zero = {
		states: [],
		response: { errors: [], isRetryable: false, completionAction: { actions } },
	};
	return `5:"f54a4d9f94904eb227a6c1307124edd6"\n4:[]\n0:${JSON.stringify(zero)}\n`;
}

const COMMENT_URN = "urn:li:comment:(activity:7515389700782817280,7516091798717480963)";

function commentRequest({
	sduiId,
	text,
	threadUrn = POST_THREAD,
	answer = commentAnswer(COMMENT_URN),
}: {
	sduiId: string;
	text: string;
	threadUrn?: object;
	answer?: string;
}): Captured {
	const requestedArguments = {
		$type: "proto.sdui.actions.requests.RequestedArguments",
		requestedStateKeys: [{ key: { value: { $case: "id", id: BOX } } }],
		payload: {
			optimisticKey: "auto-component-e886070f-e235-442e-aec5-caa512357ce3",
			collection: {
				updateKey: {
					feedType: 3,
					items: [
						{
							feedUpdateUrn: {
								updateUrnActivityUrn: {
									activityUrn: { activityId: "7515389700782817280" },
								},
							},
							trackingId: "5vFYqBfMQKK+t2gxSR9czg==",
						},
					],
				},
				threadUrn,
			},
			commentFieldBinding: { key: BOX, namespace: "MemoryNamespace" },
			threadUrn,
		},
	};
	const states = [
		{
			key: BOX,
			namespace: "MemoryNamespace",
			value: text,
			originalProtoCase: "stringValue",
			protoKey: { $type: "proto.sdui.Key", value: { $case: "id", id: BOX } },
		},
	];
	return captured({
		url: LIKE_URL.replace("com.linkedin.sdui.reactions.create", sduiId),
		requestBody: JSON.stringify({
			requestId: sduiId,
			serverRequest: { requestId: sduiId, requestedArguments },
			states,
			requestedArguments,
			screenId: "com.linkedin.sdui.flagshipnav.feed.UpdateDetail",
			knownTemplateIds: [],
		}),
		responseBody: answer,
	});
}

const CREATE = "com.linkedin.sdui.comments.createComment";

describe("engagedIn, commenting", () => {
	// The user's comment on Ammar's post as LinkedIn sent it since October 2026, trimmed to what
	// is read: the thread inside the payload's `collection`, the post named by its share, and
	// the text both as the box's plain state and its rich one. Chrome gives no answer.
	it("reads a comment whose thread is in the payload's collection", () => {
		const box =
			"EgsIgoDI+P6ymsjQAQ-s6HSAQk-qFjL2v3-Eah56n22nsh8bga2pUcz1ihvbbUFeedType_FEED_DETAIL";
		const text =
			"وتعاونوا على البر والتقوى. جزاك الله خيرا يا عمار، وربنا يوفق خالد ويرزقه الفرصة اللي تناسبه.";
		const threadUrn = {
			threadUrnUgcPostThreadUrn: {
				userGeneratedContentPostUrn: { userGeneratedContentId: "7514314028903628801" },
			},
		};
		const body = {
			requestId: CREATE,
			states: [
				{ key: `commentBoxText-${box}`, namespace: "MemoryNamespace", value: text },
				{
					key: `richCommentBoxText-${box}`,
					namespace: "MemoryNamespace",
					value: { text, attribute: [], $type: "TextModel", source: "local" },
				},
				{ key: `commentBoxExternalImageUrl-${box}`, namespace: "MemoryNamespace", value: "" },
			],
			requestedArguments: {
				payload: {
					optimisticKey: "auto-component-78cd6374-9529-4ed0-aebf-a6fefce74c35",
					collection: {
						updateKey: {
							feedType: 3,
							items: [
								{
									feedUpdateUrn: {
										updateUrnActivityUrn: { activityUrn: { activityId: "7515992340226887680" } },
									},
								},
							],
						},
						threadUrn,
					},
				},
			},
		};
		const posted = captured({
			url: `https://www.linkedin.com/flagship-web/rsc-action/actions/server-request?sduiid=${CREATE}`,
			requestBody: JSON.stringify(body),
			responseBody: null,
		});

		expect(engagedIn(posted)).toEqual({
			kind: "post",
			linkedinId: "7514314028903628801",
			made: { part: "comment", text, urn: null },
		});
	});

	it("reads a comment posted on a post, with its text and URN", () => {
		const posted = commentRequest({
			sduiId: CREATE,
			text: "Mystery solved ya Ahmed 😄",
		});
		expect(engagedIn(posted)).toEqual({
			kind: "post",
			linkedinId: "7515389700782817280",
			made: {
				part: "comment",
				text: "Mystery solved ya Ahmed 😄",
				urn: COMMENT_URN,
			},
		});
	});

	it("reads a comment whose answer does not show it, with no URN", () => {
		const answer = '4:[]\n0:{"states":[],"response":{"errors":[]}}\n';
		const posted = commentRequest({ sduiId: CREATE, text: "Nice", answer });
		expect(engagedIn(posted)?.made).toEqual({
			part: "comment",
			text: "Nice",
			urn: null,
		});
	});

	it("reads a comment whose answer is gone, with no URN", () => {
		const posted = {
			...commentRequest({ sduiId: CREATE, text: "Nice" }),
			responseBody: null,
		};
		expect(engagedIn(posted)?.made).toEqual({
			part: "comment",
			text: "Nice",
			urn: null,
		});
	});

	// The answer shows the comment replied to as well as the reply; the reply's URN is kept.
	it("reads a reply to a comment, on that comment", () => {
		const reply = "urn:li:comment:(activity:7515389700782817280,7516200000000000000)";
		const replied = commentRequest({
			sduiId: CREATE,
			text: "Thank you!",
			threadUrn: COMMENT_THREAD,
			answer: commentAnswer(COMMENT_URN) + commentAnswer(reply),
		});
		expect(engagedIn(replied)).toEqual({
			kind: "comment",
			linkedinId: "7516091798717480963",
			made: { part: "comment", text: "Thank you!", urn: reply },
		});
	});

	it("ignores the courtesy reminder, which only checks the comment before it is posted", () => {
		const checked = commentRequest({
			sduiId: "com.linkedin.sdui.requests.comments.courtesyReminder",
			text: "Mystery solved ya Ahmed 😄",
		});
		expect(engagedIn(checked)).toBeNull();
	});

	it("ignores a comment with no words, such as an image alone", () => {
		const blank = commentRequest({
			sduiId: "com.linkedin.sdui.comments.createComment",
			text: " ",
		});
		expect(engagedIn(blank)).toBeNull();
	});
});

// A repost with the user's thoughts, as the share box sent it (recorded in Chrome, October 2026),
// cut to a few of its states; Chrome kept no answer for it.
const SHARE_URL = LIKE_URL.replace(
	"com.linkedin.sdui.reactions.create",
	"com.linkedin.sdui.requests.sharing.CreatePost",
);

function shareRequest(states: Record<string, unknown>): Captured {
	const asStates = Object.entries(states).map(([key, value]) => ({
		key,
		namespace: "MemoryNamespace",
		value,
		originalProtoCase: "stringValue",
		protoKey: { $type: "proto.sdui.Key", value: { $case: "id", id: key } },
	}));
	const requestedArguments = {
		$type: "proto.sdui.actions.requests.RequestedArguments",
		requestedStateKeys: [],
		payload: {
			shareBoxMode: {
				key: "ShareBoxshareBoxMode",
				namespace: "MemoryNamespace",
			},
			repostingThreadUrnString: {
				key: "ShareBoxrepostingThreadUrnBinding",
				namespace: "MemoryNamespace",
			},
		},
	};
	return captured({
		url: SHARE_URL,
		requestBody: JSON.stringify({
			requestId: "com.linkedin.sdui.requests.sharing.CreatePost",
			serverRequest: {
				requestId: "com.linkedin.sdui.requests.sharing.CreatePost",
				requestedArguments,
			},
			states: asStates,
			requestedArguments,
			screenId: "com.linkedin.sdui.flagshipnav.sharing.ShareCompose",
			knownTemplateIds: [],
		}),
		responseBody: null,
	});
}

const REPOSTING = {
	ShareBoxrichCommentaryTextMemoryBinding: {
		text: "لو ال AI هو اللي هيحاسب. ",
		$type: "TextModel",
	},
	ShareBoxshareLifeCycleState: "ShareLifeCycleState_PUBLISHED",
	ShareBoxparentUrnBinding: "urn:li:activity:7515652733564084224",
	ShareBoxshareBoxMode: "Repost",
	ShareBoxrepostingThreadUrnBinding: "urn:li:activity:7515652733564084224",
	ShareBoxscheduledPublishTime: { type: "bigint", value: "0" },
};

describe("engagedIn, reposting", () => {
	it("reads a repost with the user's thoughts, on the post reposted", () => {
		expect(engagedIn(shareRequest(REPOSTING))).toEqual({
			kind: "post",
			linkedinId: "7515652733564084224",
			made: { part: "repost", urn: null },
		});
	});

	it("ignores the user's own post, published through the same share box", () => {
		const own = {
			...REPOSTING,
			ShareBoxshareBoxMode: "Create",
			ShareBoxrepostingThreadUrnBinding: "",
		};
		expect(engagedIn(shareRequest(own))).toBeNull();
	});

	it("ignores a repost scheduled for later, or whose time no longer reads as expected", () => {
		const later = { type: "bigint", value: "1791000000000" };
		const scheduled = { ...REPOSTING, ShareBoxscheduledPublishTime: later };
		const unreadable = {
			...REPOSTING,
			ShareBoxscheduledPublishTime: "tomorrow",
		};
		expect(engagedIn(shareRequest(scheduled))).toBeNull();
		expect(engagedIn(shareRequest(unreadable))).toBeNull();
	});

	it("reads a repost whose box sends no scheduled time as published now", () => {
		const { ShareBoxscheduledPublishTime: _, ...unscheduled } = REPOSTING;
		expect(engagedIn(shareRequest(unscheduled))?.made).toEqual({
			part: "repost",
			urn: null,
		});
	});

	it("ignores a repost that names no post", () => {
		const nameless = {
			...REPOSTING,
			ShareBoxrepostingThreadUrnBinding: "urn:li:share:1",
		};
		expect(engagedIn(shareRequest(nameless))).toBeNull();
	});
});

describe("madeCommentUrn", () => {
	it("finds the comment the answer shows, skipping the one replied to", () => {
		const answer = commentAnswer(COMMENT_URN);
		expect(madeCommentUrn(answer, null)).toBe(COMMENT_URN);
		expect(madeCommentUrn(answer, "7516091798717480963")).toBeNull();
		expect(madeCommentUrn("0:{}", null)).toBeNull();
	});

	it("finds a comment on a post LinkedIn names by its ugcPost", () => {
		const urn = "urn:li:comment:(ugcPost:7514314028903628801,7516091798717480963)";
		expect(madeCommentUrn(commentAnswer(urn), null)).toBe(urn);
	});
});

describe("sduiIdOf", () => {
	it.each([
		[LIKE_URL, "com.linkedin.sdui.reactions.create"],
		["https://www.linkedin.com/flagship-web/rsc-action/actions/server-request", null],
		["https://www.linkedin.com/voyager/api/feed/updates?sduiid=x", null],
		["https://evil.example/flagship-web/rsc-action/actions/server-request?sduiid=x", null],
		["not a url", null],
	])("%s → %s", (url, expected) => {
		expect(sduiIdOf(url)).toBe(expected);
	});
});

describe("accepted", () => {
	it.each([
		[LIKE_ANSWER, true],
		['0:{"response":{"errors":[{"message":"no"}]}}', false],
		["1:[]", false],
		["0:{not json", false],
		["<html></html>", false],
	])("%j → %s", (answer, expected) => {
		expect(accepted(answer)).toBe(expected);
	});
});
