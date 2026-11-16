//! The proposal routes (src/proposals.rs), called over HTTP on the real build (packages/testing):
//! what a scrape's results open, the writer's lease and answer as a desktop makes them, what the
//! lead's owner does with a proposal after, and who may do what.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at once
//! without meeting. A lease running out takes 15 minutes, which a test can't wait for; the
//! statement that takes an expired one over is the same that takes a new one.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::collected::{activity, jane_collected, written};
use support::people::{As, Test, text};

/// A scrape's results open a proposal for each new post and comment, for the lead's owner's
/// writer; a reaction gets none, and an activity found again opens nothing more.
fn opens_a_proposal_for_each_new_post_and_comment(test: &Test) {
    let (jane, org, lead) = jane_collected(test);

    let first = test.by(&jane).lease(&org).expect("a proposal waits");
    let second = test.by(&jane).lease(&org).expect("a second proposal waits");
    assert_eq!(test.by(&jane).lease(&org), None, "the reaction has none");

    let mut kinds = [
        (
            text(&first["proposal"]["kind"]),
            text(&first["activity"]["kind"]),
        ),
        (
            text(&second["proposal"]["kind"]),
            text(&second["activity"]["kind"]),
        ),
    ];
    kinds.sort();
    assert_eq!(
        kinds.map(|(proposal, activity)| format!("{proposal} {activity}")),
        ["comment post", "reply comment"]
    );
    let proposal = &first["proposal"];
    assert_eq!(proposal["status"], "writing");
    assert_eq!(proposal["leadId"], json!(lead));
    assert_eq!(proposal["ownerId"], json!(jane.id));
    assert_eq!(proposal["choices"], json!([]));
    assert!(
        proposal.get("leaseId").is_none(),
        "the lease isn't the proposal's"
    );
    assert_ne!(first["lease"], second["lease"]);
    assert!(first["until"].as_i64().unwrap() > first["proposal"]["createdAt"].as_i64().unwrap());

    // Found again, with a new post: only the new post is proposed for.
    test.by(&jane).scraped(&org, &lead, &["p1", "c1", "p2"]);
    let third = test.by(&jane).lease(&org).expect("the new post's proposal");
    assert_eq!(third["activity"]["url"], json!(activity("p2")["url"]));
    assert_eq!(test.by(&jane).lease(&org), None);
}

/// The writer answers under its lease: the proposal is written, with its choices, its pick and
/// its suggestion, the activity gets its summary and importance, and the transcript is kept.
/// The same answer again is refused: the lease is gone.
fn writes_a_proposal_under_its_lease(test: &Test) {
    let (jane, org, lead) = jane_collected(test);
    let tag = test.by(&jane).post(
        &format!("/v1/orgs/{org}/tags"),
        json!({ "name": "Hiring", "description": "A job they share." }),
    );
    assert_eq!(tag.status, StatusCode::CREATED, "{tag:?}");
    let leased = test.by(&jane).lease_kind(&org, "comment");
    let mut body = written(&leased);
    body["importance"] = json!("high");
    // A tag removed while Claude wrote is skipped.
    body["tagIds"] = json!([tag.body["id"], "removed"]);

    let answered = test.by(&jane).answer(&org, &leased, body.clone());

    assert_eq!(answered.status, StatusCode::OK, "{answered:?}");
    let proposal = &answered.body;
    assert_eq!(proposal["status"], "written");
    assert_eq!(
        proposal["suggestion"],
        json!({ "reaction": "like", "action": "comment", "reason": "Why" })
    );
    let choices: Vec<(i64, String, bool)> = proposal["choices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|choice| {
            (
                choice["position"].as_i64().unwrap(),
                text(&choice["text"]),
                choice["pick"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        choices,
        [
            (1, "Which roles?".to_string(), false),
            (2, "Congrats!".to_string(), true),
            (3, "Remote too?".to_string(), false)
        ]
    );
    let activities = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/leads/{lead}/activities"))
        .body;
    let post = activities["activities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|activity| activity["kind"] == "post")
        .unwrap();
    assert_eq!(post["summary"], "منشور عن التوظيف.");
    assert_eq!(post["importance"], "high");

    let id = text(&proposal["id"]);
    let transcript = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/proposals/{id}/transcript"));
    assert_eq!(transcript.status, StatusCode::OK);
    assert_eq!(transcript.body, body["transcript"]);

    let again = test.by(&jane).answer(&org, &leased, body);
    assert_eq!(again.status, StatusCode::CONFLICT, "{again:?}");
    let shown = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/proposals/{id}"));
    assert_eq!(shown.body, *proposal);
}

/// A reply has neither a summary nor a suggestion; a post Claude suggests only reacting to keeps
/// no comments.
fn writes_a_reply_and_a_post_without_comments(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let (post, reply) = test.by(&jane).lease_both(&org);

    let replied = test.by(&jane).answer(&org, &reply, written(&reply));
    let mut liked = written(&post);
    liked["suggestion"] = json!({ "reaction": "celebrate", "action": "none", "reason": "A win." });
    let reacted = test.by(&jane).answer(&org, &post, liked);

    assert_eq!(replied.status, StatusCode::OK, "{replied:?}");
    assert_eq!(replied.body["suggestion"], Value::Null);
    assert_eq!(replied.body["choices"].as_array().unwrap().len(), 3);
    assert_eq!(reacted.status, StatusCode::OK, "{reacted:?}");
    assert_eq!(reacted.body["suggestion"]["action"], "none");
    assert_eq!(reacted.body["choices"], json!([]));
}

/// A change to a writer's answer.
type Change = dyn Fn(&mut Value);

/// An answer of the wrong shape is refused, saying why, and changes nothing: the proposal is
/// still the writer's to answer.
fn refuses_an_answer_of_the_wrong_shape(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let (post, reply) = test.by(&jane).lease_both(&org);
    let with = |leased: &Value, change: &Change| {
        let mut body = written(leased);
        change(&mut body);
        test.by(&jane).answer(&org, leased, body)
    };

    let cases: [(&Value, &Change, &str); 6] = [
        (
            &post,
            &|body| body["pick"] = json!(4),
            "pick 4 is not 1, 2 or 3",
        ),
        (
            &post,
            &|body| body["choices"] = json!([{ "text": "a", "reason": "r" }]),
            "1 choices instead of 3",
        ),
        (
            &post,
            &|body| body["choices"][1]["text"] = json!(" "),
            "choice 2 has no text",
        ),
        (
            &post,
            &|body| body["summary"] = json!("  "),
            "the post has no summary",
        ),
        (
            &reply,
            &|body| {
                body["suggestion"] = json!({ "reaction": "like", "action": "none", "reason": "x" })
            },
            "a reply has no suggestion",
        ),
        (
            &post,
            &|body| body["choices"][0]["text"] = json!("é".repeat(1251)),
            "choice 1 is 1251 characters, over 1250",
        ),
    ];
    for (leased, change, error) in cases {
        let refused = with(leased, change);
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{error}");
        assert_eq!(refused.error(), error);
    }
    let unknown = with(&post, &|body| body["status"] = json!("written"));
    assert_eq!(unknown.status, StatusCode::BAD_REQUEST);
    let stolen = with(&post, &|body| body["lease"] = json!("not-the-lease"));
    assert_eq!(stolen.status, StatusCode::CONFLICT);

    let answered = test.by(&jane).answer(&org, &post, written(&post));
    assert_eq!(answered.status, StatusCode::OK, "{answered:?}");
}

/// A writer that can't write a proposal says why, under its lease; the owner retries it, and it
/// waits for the writer again.
fn fails_and_retries_a_proposal(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let leased = test.by(&jane).lease_kind(&org, "comment");
    let id = text(&leased["proposal"]["id"]);
    let fail = |lease: &Value, error: &str| {
        test.by(&jane).post(
            &format!("/v1/orgs/{org}/proposals/{id}/fail"),
            json!({ "lease": lease, "error": error, "transcript": { "attempts": [] } }),
        )
    };
    let retry = || {
        test.by(&jane)
            .post(&format!("/v1/orgs/{org}/proposals/{id}/retry"), json!({}))
    };

    assert_eq!(retry().status, StatusCode::CONFLICT, "it hasn't failed");
    assert_eq!(fail(&leased["lease"], "  ").status, StatusCode::BAD_REQUEST);
    let failed = fail(&leased["lease"], " Claude timed out ");
    assert_eq!(failed.status, StatusCode::OK, "{failed:?}");
    assert_eq!(
        (&failed.body["status"], &failed.body["error"]),
        (&json!("failed"), &json!("Claude timed out"))
    );
    assert_eq!(fail(&leased["lease"], "again").status, StatusCode::CONFLICT);

    let retried = retry();
    assert_eq!(retried.status, StatusCode::OK);
    assert_eq!(
        (&retried.body["status"], &retried.body["error"]),
        (&json!("writing"), &Value::Null)
    );
    let again = test.by(&jane).lease_kind(&org, "comment");
    assert_eq!(again["proposal"]["id"], json!(id));
    assert_ne!(again["lease"], leased["lease"]);
}

/// One request cancels many of one's proposals not written yet: one being written by id, an
/// unknown one passed over, then all the rest; another member's request leaves them be. The
/// writer's late answer is refused, asked again it cancels none, a cancelled one is retried, and
/// more than 1,000 ids are refused.
fn cancels_many_proposals_at_once(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let leased = test.by(&jane).lease_kind(&org, "comment");
    let post = text(&leased["proposal"]["id"]);
    let omar = test.person("omar");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let cancel = |by: &As, body: Value| {
        let answer = by.post(&format!("/v1/orgs/{org}/proposals/cancel"), body);
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body["ids"]
            .as_array()
            .expect("the ids cancelled")
            .iter()
            .map(text)
            .collect::<Vec<String>>()
    };

    let by_id = cancel(
        &test.by(&jane),
        json!({ "from": "ids", "ids": [post, "nope"] }),
    );
    assert_eq!(by_id, [post.as_str()]);
    let shown = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/proposals/{post}"));
    assert_eq!(shown.body["status"], "cancelled");
    let late = test.by(&jane).answer(&org, &leased, written(&leased));
    assert_eq!(late.status, StatusCode::CONFLICT, "{late:?}");
    assert!(cancel(&test.by(&omar), json!({ "from": "all" })).is_empty());
    assert_eq!(
        cancel(&test.by(&jane), json!({ "from": "all" })).len(),
        1,
        "the reply"
    );
    assert_eq!(test.by(&jane).lease(&org), None, "none waits");
    assert!(cancel(&test.by(&jane), json!({ "from": "all" })).is_empty());

    let retried = test
        .by(&jane)
        .post(&format!("/v1/orgs/{org}/proposals/{post}/retry"), json!({}));
    assert_eq!(retried.status, StatusCode::OK, "{retried:?}");
    assert_eq!(retried.body["status"], "writing");

    let too_many: Vec<String> = (0..1001).map(|n| n.to_string()).collect();
    for refused in [
        json!({ "from": "ids", "ids": too_many }),
        json!({ "from": "everything" }),
    ] {
        assert_eq!(
            test.by(&jane)
                .post(&format!("/v1/orgs/{org}/proposals/cancel"), refused.clone())
                .status,
            StatusCode::BAD_REQUEST,
            "{refused}"
        );
    }
}

/// The owner revises a written proposal's choices and changes its suggestion, as Claude does
/// with them in a chat: a suggestion not to comment drops the comments, and a revision gives
/// them back.
fn revises_a_written_proposal(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let (post, reply) = test.by(&jane).lease_both(&org);
    let (post_id, reply_id) = (
        text(&post["proposal"]["id"]),
        text(&reply["proposal"]["id"]),
    );
    let revise = |id: &str, choices: Value, pick: i64| {
        test.by(&jane).put(
            &format!("/v1/orgs/{org}/proposals/{id}/choices"),
            json!({ "choices": choices, "pick": pick }),
        )
    };
    let suggest = |id: &str, action: &str, reason: &str| {
        test.by(&jane).put(
            &format!("/v1/orgs/{org}/proposals/{id}/suggestion"),
            json!({ "reaction": "insightful", "action": action, "reason": reason }),
        )
    };
    let three = json!([
        { "text": "One", "reason": "a" },
        { "text": "Two", "reason": "b" },
        { "text": "Three", "reason": "c" },
    ]);

    assert_eq!(
        revise(&post_id, three.clone(), 1).status,
        StatusCode::CONFLICT,
        "still being written"
    );
    for leased in [&post, &reply] {
        let answered = test.by(&jane).answer(&org, leased, written(leased));
        assert_eq!(answered.status, StatusCode::OK, "{answered:?}");
    }

    let revised = revise(&post_id, three.clone(), 3);
    assert_eq!(revised.status, StatusCode::OK, "{revised:?}");
    let texts: Vec<(String, bool)> = revised.body["choices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|choice| (text(&choice["text"]), choice["pick"].as_bool().unwrap()))
        .collect();
    assert_eq!(
        texts,
        [
            ("One".to_string(), false),
            ("Two".to_string(), false),
            ("Three".to_string(), true)
        ]
    );
    assert_eq!(
        revise(&post_id, json!([{ "text": "One", "reason": "a" }]), 1).status,
        StatusCode::BAD_REQUEST
    );

    let reposted = suggest(&post_id, "repost", " Useful. ");
    assert_eq!(reposted.status, StatusCode::OK, "{reposted:?}");
    assert_eq!(
        reposted.body["suggestion"],
        json!({ "reaction": "insightful", "action": "repost", "reason": "Useful." })
    );
    assert_eq!(reposted.body["choices"], json!([]));
    assert_eq!(
        revise(&post_id, three, 1).body["choices"]
            .as_array()
            .unwrap()
            .len(),
        3
    );

    assert_eq!(
        suggest(&post_id, "comment", "  ").status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        suggest(&reply_id, "comment", "Why").status,
        StatusCode::CONFLICT,
        "a reply takes no suggestion"
    );
}

/// Any member reads a proposal; only the lead's owner's writer leases and answers it, and only
/// the owner retries or revises it or reads its transcript. Outside the org, it doesn't exist.
fn keeps_a_proposal_to_its_leads_owner(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let omar = test.person("omar");
    let lina = test.person("lina");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let leased = test.by(&jane).lease_kind(&org, "comment");
    let id = text(&leased["proposal"]["id"]);

    assert_eq!(test.by(&omar).lease(&org), None, "none of omar's leads");
    let shown = test
        .by(&omar)
        .get(&format!("/v1/orgs/{org}/proposals/{id}"));
    assert_eq!(shown.status, StatusCode::OK);

    let path = |action: &str| format!("/v1/orgs/{org}/proposals/{id}/{action}");
    let owners = [
        test.by(&omar).answer(&org, &leased, written(&leased)),
        test.by(&omar).post(
            &path("fail"),
            json!({ "lease": leased["lease"], "error": "x" }),
        ),
        test.by(&omar).post(&path("retry"), json!({})),
        test.by(&omar)
            .put(&path("choices"), json!({ "choices": [], "pick": 1 })),
        test.by(&omar).put(
            &path("suggestion"),
            json!({ "reaction": "like", "action": "none", "reason": "x" }),
        ),
        test.by(&omar).get(&path("transcript")),
    ];
    for answer in owners {
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{answer:?}");
    }

    let outside = [
        test.by(&lina)
            .post(&format!("/v1/orgs/{org}/proposals/lease"), json!({})),
        test.by(&lina)
            .get(&format!("/v1/orgs/{org}/proposals/{id}")),
        test.by(&lina).answer(&org, &leased, written(&leased)),
        test.by(&lina).get(&path("transcript")),
    ];
    for answer in outside {
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{answer:?}");
    }

    let answered = test.by(&jane).answer(&org, &leased, written(&leased));
    assert_eq!(answered.status, StatusCode::OK, "{answered:?}");
}

/// A proposal keeps the versions of the strategies it was written to, the org's and its writer's
/// own (docs/strategy.md, §8); a version given in the other's place is refused.
fn keeps_the_strategies_a_proposal_was_written_to(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let saved = |path: &str, body: Value| {
        let answer = test.by(&jane).put(&format!("/v1/orgs/{org}/{path}"), body);
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        text(&answer.body["version"]["id"])
    };
    let theirs = saved(
        "strategy",
        json!({ "positioning": { "category": "payroll software" } }),
    );
    let own = saved(
        "me/strategy",
        json!({ "role": "Head of Payroll Compliance" }),
    );
    let (post, reply) = test.by(&jane).lease_both(&org);

    let mut swapped = written(&post);
    swapped["strategyId"] = json!(own);
    let refused = test.by(&jane).answer(&org, &post, swapped);
    assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{refused:?}");
    let mut foreign = written(&post);
    foreign["memberStrategyId"] = json!(theirs);
    let refused = test.by(&jane).answer(&org, &post, foreign);
    assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{refused:?}");

    let mut body = written(&reply);
    body["strategyId"] = json!(theirs);
    body["memberStrategyId"] = json!(own);
    let answered = test.by(&jane).answer(&org, &reply, body);
    assert_eq!(answered.status, StatusCode::OK, "{answered:?}");
    assert_eq!(
        (
            &answered.body["strategyId"],
            &answered.body["memberStrategyId"]
        ),
        (&json!(theirs), &json!(own))
    );
    let unbriefed = test.by(&jane).answer(&org, &post, written(&post));
    assert_eq!(unbriefed.body["strategyId"], Value::Null, "{unbriefed:?}");
}

fn main() {
    support::people::run(
        4,
        &tests![
            opens_a_proposal_for_each_new_post_and_comment,
            writes_a_proposal_under_its_lease,
            writes_a_reply_and_a_post_without_comments,
            refuses_an_answer_of_the_wrong_shape,
            fails_and_retries_a_proposal,
            cancels_many_proposals_at_once,
            revises_a_written_proposal,
            keeps_a_proposal_to_its_leads_owner,
            keeps_the_strategies_a_proposal_was_written_to,
        ],
    );
}
