//! The engagement and response routes (src/engagements.rs), called over HTTP on the real build
//! (packages/testing): what a member records by hand and what the extension sees, each member's
//! their own; the responses LinkedIn's notifications tell of; and what came of earlier
//! proposals for a lead.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at once
//! without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::Answer;
use support::collected::{activity, jane_collected, url};
use support::people::{As, Test, text};

/// What these tests ask the API, as one person (an extension of `As`, which lives in
/// xsocial-testing).
trait Engaging {
    fn activity_id(&self, org: &str, id: &str) -> String;
    fn made(&self, org: &str, activity: &str, made: Value) -> Answer;
    fn engagements(&self, org: &str, activity: &str) -> Vec<String>;
    fn changed(&self, answer: Answer) -> Vec<String>;
}

impl Engaging for As<'_> {
    /// The id of `org`'s activity of LinkedIn id `id`, from the feed.
    fn activity_id(&self, org: &str, id: &str) -> String {
        let feed = self.get(&format!("/v1/orgs/{org}/feed"));
        let found = feed.body["activities"]
            .as_array()
            .expect("a list of activities")
            .iter()
            .find(|activity| activity["url"] == json!(url(id)))
            .unwrap_or_else(|| panic!("{id} in the feed"));
        text(&found["id"])
    }

    /// Records `made` by hand on `org`'s activity `activity`, told by the user.
    fn made(&self, org: &str, activity: &str, made: Value) -> Answer {
        self.post(
            &format!("/v1/orgs/{org}/activities/{activity}/engagements"),
            json!({ "made": made, "source": "manual" }),
        )
    }

    /// The user's engagements on `activity`, each as "part detail", in order: "reaction like",
    /// "reaction like (undone)", "repost", "comment Well said!".
    fn engagements(&self, org: &str, activity: &str) -> Vec<String> {
        let answer = self.get(&format!("/v1/orgs/{org}/activities/{activity}/engagements"));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body["engagements"]
            .as_array()
            .expect("a list of engagements")
            .iter()
            .map(|engagement| {
                let detail = match text(&engagement["part"]).as_str() {
                    "reaction" => format!(" {}", text(&engagement["reaction"])),
                    "comment" => format!(" {}", text(&engagement["text"])),
                    _ => String::new(),
                };
                let undone = match engagement["undoneAt"] {
                    Value::Null => "",
                    _ => " (undone)",
                };
                format!("{}{detail}{undone}", text(&engagement["part"]))
            })
            .collect()
    }

    /// The LinkedIn links of the activities a route answers.
    fn changed(&self, answer: Answer) -> Vec<String> {
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body["activities"]
            .as_array()
            .expect("a list of activities")
            .iter()
            .map(|activity| text(&activity["url"]))
            .collect()
    }
}

/// A post of a lead's whose LinkedIn id is `id`, all digits, as comments' URNs name their post.
fn numbered_post(id: &str) -> Value {
    let mut post = activity("p1");
    post["externalId"] = json!(id);
    post["url"] = json!(url(id));
    post
}

/// A member records what they did by hand on a lead's post: a reaction in the place of theirs, a
/// repost once, a comment once, and taking their reaction back; and a reply alone on a comment.
fn records_what_one_made_by_hand(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let post = test.by(&jane).activity_id(&org, "p1");
    let comment = test.by(&jane).activity_id(&org, "c1");
    let by = test.by(&jane);
    let like = json!({ "part": "reaction", "reaction": "like" });

    assert_eq!(by.made(&org, &post, like.clone()).status, StatusCode::OK);
    assert_eq!(by.made(&org, &post, like).status, StatusCode::CONFLICT);
    let celebrated = by.made(
        &org,
        &post,
        json!({ "part": "reaction", "reaction": "celebrate" }),
    );
    assert_eq!(celebrated.status, StatusCode::OK);
    assert_eq!(
        by.made(&org, &post, json!({ "part": "unreaction" })).status,
        StatusCode::OK
    );
    assert_eq!(
        by.made(&org, &post, json!({ "part": "unreaction" }))
            .error(),
        "There's no reaction to take back."
    );
    let repost = json!({ "part": "repost", "urn": null });
    assert_eq!(by.made(&org, &post, repost.clone()).status, StatusCode::OK);
    assert_eq!(by.made(&org, &post, repost).status, StatusCode::CONFLICT);
    let said = json!({ "part": "comment", "text": " Well said! ", "urn": null });
    assert_eq!(by.made(&org, &post, said.clone()).status, StatusCode::OK);
    assert_eq!(by.made(&org, &post, said).status, StatusCode::CONFLICT);

    assert_eq!(
        by.engagements(&org, &post),
        [
            "reaction like (undone)",
            "reaction celebrate (undone)",
            "repost",
            "comment Well said!"
        ]
    );

    let refused = [
        by.made(
            &org,
            &comment,
            json!({ "part": "reaction", "reaction": "like" }),
        ),
        by.made(
            &org,
            &post,
            json!({ "part": "comment", "text": "  ", "urn": null }),
        ),
        by.post(
            &format!("/v1/orgs/{org}/activities/{post}/engagements"),
            json!({ "made": { "part": "repost", "urn": null }, "source": "schedule" }),
        ),
    ];
    for answer in refused {
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{answer:?}");
    }
    let replied = by.made(
        &org,
        &comment,
        json!({ "part": "comment", "text": "Agreed", "urn": null }),
    );
    assert_eq!(replied.status, StatusCode::OK);
}

/// The extension names what the user did by LinkedIn's id for the post; seen again, it changes
/// nothing. A comment seen made without its URN is named by it when seen again with one.
fn records_what_the_extension_saw(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let post = test.by(&jane).activity_id(&org, "p1");
    let engaged = |made: Value| {
        test.by(&jane).post(
            &format!("/v1/orgs/{org}/engaged"),
            json!({ "kind": "post", "linkedinId": "p1", "made": made }),
        )
    };
    let like = json!({ "part": "reaction", "reaction": "like" });
    const URN: &str = "urn:li:comment:(activity:1,2)";

    assert_eq!(test.by(&jane).changed(engaged(like.clone())), [url("p1")]);
    assert!(test.by(&jane).changed(engaged(like)).is_empty());
    let unnamed = json!({ "part": "comment", "text": "Great news", "urn": null });
    assert_eq!(test.by(&jane).changed(engaged(unnamed)), [url("p1")]);
    let named = json!({ "part": "comment", "text": "Great\nnews", "urn": URN });
    assert!(test.by(&jane).changed(engaged(named)).is_empty());
    let none = test.by(&jane).post(
        &format!("/v1/orgs/{org}/engaged"),
        json!({ "kind": "post", "linkedinId": "nobodys", "made": { "part": "repost", "urn": null } }),
    );
    assert!(test.by(&jane).changed(none).is_empty());

    let engagements = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/activities/{post}/engagements"))
        .body;
    let comment = engagements["engagements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|engagement| engagement["part"] == "comment")
        .expect("the comment");
    assert_eq!(
        (&comment["source"], &comment["linkedinUrn"]),
        (&json!("extension"), &json!(URN))
    );
}

/// Each member's engagements are their own: their reaction stands beside another member's, and
/// no one else reads or deletes it. Outside the org, nothing of it exists.
fn keeps_each_members_engagements_their_own(test: &Test) {
    let (jane, org, _) = jane_collected(test);
    let omar = test.person("omar");
    let lina = test.person("lina");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let post = test.by(&jane).activity_id(&org, "p1");
    let like = json!({ "part": "reaction", "reaction": "like" });

    assert_eq!(
        test.by(&jane).made(&org, &post, like.clone()).status,
        StatusCode::OK
    );
    assert_eq!(
        test.by(&omar).made(&org, &post, like).status,
        StatusCode::OK
    );
    assert_eq!(test.by(&jane).engagements(&org, &post), ["reaction like"]);
    assert_eq!(test.by(&omar).engagements(&org, &post), ["reaction like"]);

    let janes = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/activities/{post}/engagements"))
        .body["engagements"][0]["id"]
        .clone();
    let janes = text(&janes);
    assert_eq!(
        test.by(&omar)
            .delete(&format!("/v1/orgs/{org}/engagements/{janes}"))
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&jane)
            .delete(&format!("/v1/orgs/{org}/engagements/{janes}"))
            .status,
        StatusCode::NO_CONTENT
    );
    assert!(test.by(&jane).engagements(&org, &post).is_empty());
    assert_eq!(test.by(&omar).engagements(&org, &post), ["reaction like"]);

    let outside = [
        test.by(&lina)
            .made(&org, &post, json!({ "part": "unreaction" })),
        test.by(&lina)
            .get(&format!("/v1/orgs/{org}/activities/{post}/engagements")),
        test.by(&lina)
            .post(&format!("/v1/orgs/{org}/engaged"), json!({})),
        test.by(&lina)
            .post(&format!("/v1/orgs/{org}/responses"), json!({})),
    ];
    for answer in outside {
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{answer:?}");
    }
}

/// A notification's response is recorded on the user's comment it answers, found by its id
/// whichever way LinkedIn names its post; a reply cut short is completed, by a fuller
/// notification or by the post's page. A comment made before the extension watched is recorded
/// when it is answered.
fn records_the_responses_to_ones_comments(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).add_lead(&org, "jane-doe");
    test.by(&jane)
        .scraped_items(&org, &lead, vec![numbered_post("7001")]);
    let post = test.by(&jane).activity_id(&org, "7001");
    let mine = "urn:li:comment:(activity:7001,9001)";
    let made = test.by(&jane).made(
        &org,
        &post,
        json!({ "part": "comment", "text": "Well said!", "urn": mine }),
    );
    assert_eq!(made.status, StatusCode::OK);
    let notified = |comment: &str, comment_text: Value, response: Value| {
        test.by(&jane).post(
            &format!("/v1/orgs/{org}/responses"),
            json!({
                "commentUrn": comment,
                "commentText": comment_text,
                "response": response,
                "by": { "name": " Jane Doe ", "url": "https://www.linkedin.com/in/jane-doe/" },
                "madeAt": 1_791_000_000_000_i64,
            }),
        )
    };
    let liked = json!({ "part": "reaction", "reaction": "like" });
    // The same comment, its post named by its share.
    let elsewhere = "urn:li:comment:(ugcPost:7000,9001)";
    let reply = "urn:li:comment:(activity:7001,9002)";

    let by = test.by(&jane);
    assert_eq!(
        by.changed(notified(elsewhere, Value::Null, liked.clone())),
        [url("7001")]
    );
    assert!(by.changed(notified(mine, Value::Null, liked)).is_empty());
    let cut = json!({ "part": "reply", "text": "Thanks, Ah…", "urn": reply });
    assert_eq!(
        by.changed(notified(mine, Value::Null, cut.clone())),
        [url("7001")]
    );
    assert!(by.changed(notified(mine, Value::Null, cut)).is_empty());
    let whole = json!({ "part": "reply", "text": "Thanks, Ahmed!", "urn": reply });
    assert_eq!(
        by.changed(notified(mine, Value::Null, whole)),
        [url("7001")]
    );
    let shown = by.post(
        &format!("/v1/orgs/{org}/responses/shown"),
        json!({ "replies": [{ "urn": reply, "text": "Thanks,\nAhmed!" }] }),
    );
    assert_eq!(by.changed(shown), [url("7001")]);

    let responses = by.get(&format!("/v1/orgs/{org}/activities/{post}/responses"));
    assert_eq!(responses.status, StatusCode::OK);
    // Both made at the same moment: in either order.
    let mut answers: Vec<(String, bool)> = responses.body["responses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|response| {
            let what = match text(&response["part"]).as_str() {
                "reply" => text(&response["text"]),
                _ => text(&response["reaction"]),
            };
            (what, response["byLead"].as_bool().unwrap())
        })
        .collect();
    answers.sort();
    assert_eq!(
        answers,
        [
            ("Thanks,\nAhmed!".to_string(), true),
            ("like".to_string(), true)
        ]
    );

    // Made by hand before the extension watched, recorded as it is answered.
    let earlier = "urn:li:comment:(activity:7001,9003)";
    let reacted = notified(
        earlier,
        json!("Nice post"),
        json!({ "part": "reaction", "reaction": null }),
    );
    assert_eq!(by.changed(reacted), [url("7001")]);
    // Made at the latest when it was answered: before the comment made now.
    assert_eq!(
        by.engagements(&org, &post),
        ["comment Nice post", "comment Well said!"]
    );
    let on_comments = by.post(
        &format!("/v1/orgs/{org}/engaged/comments"),
        json!({ "commentUrns": [earlier, "urn:li:share:1", mine] }),
    );
    assert_eq!(by.changed(on_comments), [url("7001")]);

    for (comment, response) in [
        (
            "urn:li:share:1",
            json!({ "part": "reaction", "reaction": "like" }),
        ),
        (mine, json!({ "part": "reply", "text": "  ", "urn": reply })),
    ] {
        assert_eq!(
            notified(comment, Value::Null, response).status,
            StatusCode::BAD_REQUEST
        );
    }
}

/// The writer reads what came of its earlier proposals for a lead: the activities the user
/// engaged with or settled, with what Claude proposed and what was done.
fn shows_what_came_of_earlier_proposals(test: &Test) {
    let (jane, org, lead) = jane_collected(test);
    let post = test.by(&jane).activity_id(&org, "p1");
    let comment = test.by(&jane).activity_id(&org, "c1");
    let by = test.by(&jane);
    assert_eq!(
        by.made(
            &org,
            &post,
            json!({ "part": "reaction", "reaction": "like" })
        )
        .status,
        StatusCode::OK
    );
    assert_eq!(
        by.post(
            &format!("/v1/orgs/{org}/activities/{comment}/settle"),
            json!({})
        )
        .status,
        StatusCode::OK
    );
    let past = |query: &str| by.get(&format!("/v1/orgs/{org}/leads/{lead}/past{query}"));

    let all = past("");
    assert_eq!(all.status, StatusCode::OK, "{all:?}");
    let mut kinds: Vec<String> = all.body["past"]
        .as_array()
        .unwrap()
        .iter()
        .map(|past| {
            format!(
                "{} {} {}",
                text(&past["activity"]["kind"]),
                text(&past["proposal"]["kind"]),
                past["engagements"].as_array().unwrap().len()
            )
        })
        .collect();
    kinds.sort();
    assert_eq!(kinds, ["comment reply 0", "post comment 1"]);
    let but_the_post = past(&format!("?except={post}"));
    assert_eq!(but_the_post.body["past"].as_array().unwrap().len(), 1);
    assert_eq!(past("?limit=0").status, StatusCode::BAD_REQUEST);
}

fn main() {
    support::people::run(
        6,
        &tests![
            records_what_one_made_by_hand,
            records_what_the_extension_saw,
            keeps_each_members_engagements_their_own,
            records_the_responses_to_ones_comments,
            shows_what_came_of_earlier_proposals,
        ],
    );
}
