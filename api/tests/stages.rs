//! The stage routes (src/stages/), called over HTTP on the real build (packages/testing): each
//! lead's stage, decided from how it and its owner stand; the connections the extension reads
//! from the lead's profile, the newest winning; the members' marks; and the stages refreshed
//! after every other write that moves one, and by the cron.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use std::thread;
use std::time::{Duration, Instant};

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::collected::activity;
use support::people::{As, Test, text};

const MINUTE_MS: i64 = 60_000;

/// How long a test waits for a stage refreshed after the answer (lib.rs, `wait_until`).
const REFRESH_WAIT: Duration = Duration::from_secs(10);

/// How often it looks meanwhile.
const REFRESH_LOOK_EVERY: Duration = Duration::from_millis(100);

const DAY_MS: i64 = 24 * 60 * MINUTE_MS;

/// The lead every test adds, as its profile is stored.
const JANE_DOE: &str = "https://www.linkedin.com/in/jane-doe";

/// What these tests ask the API, as one person (an extension of `As`, which lives in
/// xsocial-testing).
trait Staging {
    fn read_lead_stage(&self, org: &str, lead: &str) -> Value;
    fn record_connections(&self, org: &str, readings: Value) -> u64;
}

impl Staging for As<'_> {
    /// Reads `org`'s lead `lead`'s stage, with why, its connections, marks and history.
    fn read_lead_stage(&self, org: &str, lead: &str) -> Value {
        let answer = self.get(&format!("/v1/orgs/{org}/leads/{lead}/stage"));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body
    }

    /// Records `readings` of leads' connections, and returns how many were of leads.
    fn record_connections(&self, org: &str, readings: Value) -> u64 {
        let answer = self.post(
            &format!("/v1/orgs/{org}/leads/connections"),
            json!({ "readings": readings }),
        );
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body["recorded"].as_u64().expect("a count")
    }
}

/// Returns the time now, in milliseconds, as the API reads it.
fn read_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

/// Builds a reading of `lead_url`'s connection in `state`, read from the page `minutes_ago`.
fn make_reading(lead_url: &str, state: &str, minutes_ago: i64) -> Value {
    json!({
        "leadUrl": lead_url,
        "state": state,
        "source": "page",
        "seenAt": read_now_ms() - minutes_ago * MINUTE_MS,
    })
}

/// The moves in a stage's history, each as "from → to", "none" for the first's from.
fn list_moves(lead_stage: &Value) -> Vec<String> {
    lead_stage["history"]
        .as_array()
        .expect("a history")
        .iter()
        .map(|change| {
            let from_stage = match &change["fromStage"] {
                Value::Null => "none".to_string(),
                from_stage => text(from_stage),
            };
            format!("{from_stage} → {}", text(&change["toStage"]))
        })
        .collect()
}

/// A lead no one engaged with is new from its first read, its first move from no stage.
fn gives_a_new_lead_its_first_stage(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).add_lead(&org, "jane-doe");

    let lead_stage = test.by(&jane).read_lead_stage(&org, &lead);

    assert_eq!(lead_stage["stage"], "new");
    assert_eq!(lead_stage["reason"], json!({ "rule": "untouched" }));
    assert_eq!(lead_stage["line"], "Never engaged");
    assert_eq!(lead_stage["connections"], json!([]));
    assert_eq!(lead_stage["marks"], json!([]));
    assert_eq!(list_moves(&lead_stage), ["none → new"]);
    assert_eq!(
        test.by(&jane)
            .get(&format!("/v1/orgs/{org}/leads/nobody/stage"))
            .status,
        StatusCode::NOT_FOUND
    );
}

/// Has the owner comment on and react to `lead`'s post now, and the lead reply to and react to
/// the comment `days_ago`, matched by the lead's own profile in another form.
fn make_answered_comment(by: &As, org: &str, lead: &str, days_ago: i64) {
    let mut post = activity("p1");
    post["externalId"] = json!("7001");
    post["url"] = json!("https://www.linkedin.com/feed/update/urn:li:activity:7001");
    by.scraped_items(org, lead, vec![post]);
    let feed = by.get(&format!("/v1/orgs/{org}/feed"));
    let post_id = text(&feed.body["activities"][0]["id"]);
    let comment_urn = "urn:li:comment:(activity:7001,9001)";
    for made in [
        json!({ "part": "comment", "text": "Well said!", "urn": comment_urn }),
        json!({ "part": "reaction", "reaction": "like" }),
    ] {
        let answer = by.post(
            &format!("/v1/orgs/{org}/activities/{post_id}/engagements"),
            json!({ "made": made, "source": "manual" }),
        );
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
    }
    for response in [
        json!({ "part": "reply", "text": "Thanks!", "urn": "urn:li:comment:(activity:7001,9002)" }),
        json!({ "part": "reaction", "reaction": "like" }),
    ] {
        let answer = by.post(
            &format!("/v1/orgs/{org}/responses"),
            json!({
                "commentUrn": comment_urn,
                "commentText": null,
                "response": response,
                "by": { "name": "Jane Doe", "url": "https://www.linkedin.com/in/Jane-Doe/" },
                "madeAt": read_now_ms() - days_ago * DAY_MS - 5 * MINUTE_MS,
            }),
        );
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
    }
}

/// The lead's reply and reaction to the owner's comment, matched by the lead's own profile, make
/// it warm, and the owner's own reaction is counted beside the comment.
fn warms_a_lead_who_replied_and_reacted_to_the_owner(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).add_lead(&org, "jane-doe");
    let by = test.by(&jane);
    make_answered_comment(&by, &org, &lead, 0);

    let lead_stage = by.read_lead_stage(&org, &lead);

    assert_eq!(lead_stage["stage"], "warm");
    assert_eq!(lead_stage["reason"]["rule"], "replied-and-returned");
    assert_eq!(
        lead_stage["reason"]["lead"],
        json!({ "replies": 1, "reactions": 1, "views": 0 })
    );
    assert_eq!(
        lead_stage["reason"]["owner"],
        json!({ "comments": 1, "reactions": 1 })
    );
    assert_eq!(
        lead_stage["line"],
        "Replied once and reacted once after 1 comment and 1 reaction in 30 days"
    );
}

/// The page is the truth: each reading moves the stage, the newest winning, a reading of the same
/// state only seen again, an older one dropped; a profile that is no lead counts for nothing.
fn moves_the_stage_by_the_newest_reading_of_the_page(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).add_lead(&org, "jane-doe");
    let by = test.by(&jane);
    assert_eq!(by.read_lead_stage(&org, &lead)["stage"], "new");

    let invited = make_reading("linkedin.com/in/Jane-Doe/", "invited", 20);
    assert_eq!(by.record_connections(&org, json!([invited])), 1);
    let invited_stage = by.read_lead_stage(&org, &lead);
    assert_eq!(invited_stage["stage"], "invited");
    assert_eq!(invited_stage["reason"]["rule"], "invitation-pending");
    assert_eq!(invited_stage["connections"][0]["memberId"], json!(jane.id));
    assert_eq!(invited_stage["connections"][0]["state"], "invited");

    let seen_again = make_reading(JANE_DOE, "invited", 10);
    assert_eq!(by.record_connections(&org, json!([seen_again])), 1);
    let seen_again_stage = by.read_lead_stage(&org, &lead);
    assert_eq!(
        seen_again_stage["connections"][0]["since"], invited_stage["connections"][0]["since"],
        "invited since the first reading"
    );

    let older = make_reading(JANE_DOE, "connected", 30);
    by.record_connections(&org, json!([older]));
    assert_eq!(
        by.read_lead_stage(&org, &lead)["stage"],
        "invited",
        "an older reading is dropped"
    );

    let accepted = make_reading(JANE_DOE, "connected", 5);
    by.record_connections(&org, json!([accepted]));
    assert_eq!(by.read_lead_stage(&org, &lead)["stage"], "connected");

    let removed = make_reading(JANE_DOE, "not-connected", 1);
    by.record_connections(&org, json!([removed]));
    let removed_stage = by.read_lead_stage(&org, &lead);
    assert_eq!(
        removed_stage["stage"], "new",
        "the page overrules the store"
    );
    assert_eq!(
        list_moves(&removed_stage),
        [
            "none → new",
            "new → invited",
            "invited → connected",
            "connected → new"
        ]
    );

    let stranger = make_reading("https://www.linkedin.com/in/stranger", "connected", 1);
    assert_eq!(by.record_connections(&org, json!([stranger])), 0);
    let too_many: Vec<Value> = (0..101)
        .map(|_| make_reading(JANE_DOE, "connected", 1))
        .collect();
    assert_eq!(
        by.post(
            &format!("/v1/orgs/{org}/leads/connections"),
            json!({ "readings": too_many }),
        )
        .status,
        StatusCode::BAD_REQUEST
    );
}

/// Another member's connection is kept and shown, but only the owner's counts for the stage.
fn shows_another_members_connection_without_counting_it(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let lead = test.by(&jane).add_lead(&org, "jane-doe");

    let connected = make_reading(JANE_DOE, "connected", 1);
    assert_eq!(
        test.by(&omar).record_connections(&org, json!([connected])),
        1
    );

    let lead_stage = test.by(&jane).read_lead_stage(&org, &lead);
    assert_eq!(lead_stage["stage"], "new", "jane's lead, not omar's");
    assert_eq!(lead_stage["connections"][0]["memberId"], json!(omar.id));
    assert_eq!(lead_stage["connections"][0]["state"], "connected");
}

/// A connected lead marked messaged is messaged, and back to connected once the mark is taken
/// back; a converted one is converted. A mark is set once, by any member; an unknown mark, a lead
/// of no one's and someone outside the org are refused.
fn moves_a_connected_lead_by_its_marks(test: &Test) {
    let jane = test.person("jane");
    let lina = test.person("lina");
    let org = test.by(&jane).org("Acme");
    let lead = test.by(&jane).add_lead(&org, "jane-doe");
    let by = test.by(&jane);
    by.record_connections(&org, json!([make_reading(JANE_DOE, "connected", 1)]));
    let marks_path = format!("/v1/orgs/{org}/leads/{lead}/marks");

    assert_eq!(
        by.put(&format!("{marks_path}/messaged"), json!({})).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        by.put(&format!("{marks_path}/messaged"), json!({})).status,
        StatusCode::NO_CONTENT,
        "set once"
    );
    let messaged_stage = by.read_lead_stage(&org, &lead);
    assert_eq!(messaged_stage["stage"], "messaged");
    assert_eq!(messaged_stage["marks"].as_array().map(Vec::len), Some(1));
    assert_eq!(messaged_stage["marks"][0]["memberId"], json!(jane.id));

    assert_eq!(
        by.delete(&format!("{marks_path}/messaged")).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(by.read_lead_stage(&org, &lead)["stage"], "connected");
    by.put(&format!("{marks_path}/converted"), json!({}));
    assert_eq!(by.read_lead_stage(&org, &lead)["stage"], "converted");

    assert_eq!(
        by.put(&format!("{marks_path}/lukewarm"), json!({})).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        by.put(
            &format!("/v1/orgs/{org}/leads/nobody/marks/messaged"),
            json!({})
        )
        .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&lina)
            .put(&format!("{marks_path}/messaged"), json!({}))
            .status,
        StatusCode::NOT_FOUND,
        "lina is no member"
    );
}

/// The stage settings of a 60-day window, the others at their defaults.
fn make_60_day_window() -> Value {
    json!({
        "warm": { "windowDays": 60, "signals": 2, "comments": 3 },
        "cold": { "comments": 5, "silenceDays": 45 },
        "inviteDays": 30,
    })
}

/// A preview counts each stage by the saved settings and by others, changing nothing; an admin's
/// saving them moves the leads' stages; a member may preview but not save, and settings out of
/// their limits are refused.
fn previews_and_saves_the_stage_settings(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let lead = test.by(&jane).add_lead(&org, "jane-doe");
    let by = test.by(&jane);
    // Answered 40 days ago: out of the default 30-day window, in a 60-day one.
    make_answered_comment(&by, &org, &lead, 40);
    assert_eq!(by.read_lead_stage(&org, &lead)["stage"], "warming");

    let preview = test.by(&omar).post(
        &format!("/v1/orgs/{org}/stages/preview"),
        json!({ "stageRule": make_60_day_window() }),
    );
    assert_eq!(preview.status, StatusCode::OK, "{preview:?}");
    let counts = preview.body["counts"].as_array().expect("counts");
    assert_eq!(counts.len(), 9, "every stage");
    let find_count = |stage: &str| {
        counts
            .iter()
            .find(|count| count["stage"] == stage)
            .cloned()
            .unwrap_or(Value::Null)
    };
    assert_eq!(
        find_count("warming"),
        json!({ "stage": "warming", "saved": 1, "proposed": 0 })
    );
    assert_eq!(
        find_count("warm"),
        json!({ "stage": "warm", "saved": 0, "proposed": 1 })
    );
    assert_eq!(
        by.read_lead_stage(&org, &lead)["stage"],
        "warming",
        "a preview changes nothing"
    );

    let settings_path = format!("/v1/orgs/{org}/settings");
    assert_eq!(
        test.by(&omar)
            .put(&settings_path, json!({ "stageRule": make_60_day_window() }))
            .status,
        StatusCode::FORBIDDEN
    );
    let no_window = json!({
        "warm": { "windowDays": 0, "signals": 2, "comments": 3 },
        "cold": { "comments": 5, "silenceDays": 45 },
        "inviteDays": 30,
    });
    assert_eq!(
        by.put(&settings_path, json!({ "stageRule": no_window }))
            .error(),
        "The warm window is 1 to 365 days."
    );
    let saved = by.put(&settings_path, json!({ "stageRule": make_60_day_window() }));
    assert_eq!(saved.status, StatusCode::OK, "{saved:?}");
    assert_eq!(saved.body["stageRule"], make_60_day_window());
    assert_eq!(by.read_lead_stage(&org, &lead)["stage"], "warm");
}

/// A list read decides every lead never decided before it answers, so a stage filter keeps a
/// lead just added, with no refresh or sweep in between.
fn decides_the_undecided_before_listing(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let by = test.by(&jane);
    let lead = by.add_lead(&org, "jane-doe");

    let new_page = by.get(&format!("/v1/orgs/{org}/leads?stages=new"));
    let every_lead = by.get(&format!("/v1/orgs/{org}/leads/all"));

    assert_eq!(new_page.body["leads"][0]["id"], json!(lead), "{new_page:?}");
    assert_eq!(every_lead.body["leads"][0]["stage"], "new");
}

/// The lead lists carry each lead's stage and filter by it; a stage that is none is refused.
fn lists_the_leads_by_their_stage(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let by = test.by(&jane);
    let invited_lead = by.add_lead(&org, "jane-doe");
    let new_lead = by.add_lead(&org, "mo-salah");
    by.record_connections(&org, json!([make_reading(JANE_DOE, "invited", 1)]));
    by.read_lead_stage(&org, &new_lead);

    let list_lead_ids = |query: &str| -> Vec<String> {
        let page = by.get(&format!("/v1/orgs/{org}/leads{query}"));
        assert_eq!(page.status, StatusCode::OK, "{page:?}");
        page.body["leads"]
            .as_array()
            .expect("a list of leads")
            .iter()
            .map(|lead| text(&lead["id"]))
            .collect()
    };
    assert_eq!(
        list_lead_ids("?stages=invited"),
        std::slice::from_ref(&invited_lead)
    );
    assert_eq!(
        list_lead_ids("?stages=new,invited"),
        [invited_lead.clone(), new_lead.clone()]
    );
    assert_eq!(list_lead_ids(""), [invited_lead.clone(), new_lead]);
    let all_leads = by.get(&format!("/v1/orgs/{org}/leads/all"));
    assert_eq!(all_leads.body["leads"][0]["stage"], "invited");
    // A run's candidates carry it too, for the desktop to check before the connection first.
    let candidates = by.get(&format!("/v1/orgs/{org}/runs/candidates"));
    assert_eq!(candidates.body["leads"][0]["stage"], "invited");
    assert_eq!(
        candidates.body["leads"][1]["stage"], "new",
        "{candidates:?}"
    );
    assert_eq!(
        by.get(&format!("/v1/orgs/{org}/leads?stages=hot")).error(),
        "\"hot\" is no stage of a lead."
    );
}

/// An admin refreshes every lead's stage, answering how many moved: none, once the leads added
/// were given their first stage after being added; a member may not.
fn refreshes_every_leads_stage_for_an_admin(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let by = test.by(&jane);
    let first_lead = by.add_lead(&org, "jane-doe");
    let second_lead = by.add_lead(&org, "mo-salah");
    wait_for_listed_stage(&by, &org, "", &first_lead, "new");
    wait_for_listed_stage(&by, &org, "", &second_lead, "new");
    let refresh_path = format!("/v1/orgs/{org}/stages/refresh");

    let refreshed = by.post(&refresh_path, json!({}));
    assert_eq!(refreshed.status, StatusCode::OK, "{refreshed:?}");
    assert_eq!(refreshed.body["moved"], 0, "both new already");
    assert_eq!(
        test.by(&omar).post(&refresh_path, json!({})).status,
        StatusCode::FORBIDDEN
    );
}

/// Waits until the lead `lead` of `org` shows `stage` in the page of leads `query` asks for
/// (`?archived=true`, or "" for those on the list), as the refresh after a write runs once its
/// answer is sent; panics when it doesn't within [`REFRESH_WAIT`].
fn wait_for_listed_stage(by: &As, org: &str, query: &str, lead: &str, stage: &str) {
    let started = Instant::now();
    loop {
        let page = by.get(&format!("/v1/orgs/{org}/leads{query}"));
        let listed_stage = page.body["leads"]
            .as_array()
            .and_then(|leads| leads.iter().find(|listed| listed["id"] == json!(lead)))
            .map(|listed| listed["stage"].clone());
        if listed_stage == Some(json!(stage)) {
            return;
        }
        assert!(
            started.elapsed() < REFRESH_WAIT,
            "{lead} never listed {stage}: {listed_stage:?}"
        );
        thread::sleep(REFRESH_LOOK_EVERY);
    }
}

/// Every write that moves a stage refreshes it after its answer, with no read of the stage: a
/// lead added is new, commented on warming, answered warm, archived abandoned, unarchived warm
/// again.
fn refreshes_a_stage_after_each_write_that_moves_it(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let by = test.by(&jane);
    let lead = by.add_lead(&org, "jane-doe");
    wait_for_listed_stage(&by, &org, "", &lead, "new");

    make_answered_comment(&by, &org, &lead, 0);
    wait_for_listed_stage(&by, &org, "", &lead, "warm");

    let archived = by.post(
        &format!("/v1/orgs/{org}/leads/archive"),
        json!({ "leads": [JANE_DOE] }),
    );
    assert_eq!(archived.status, StatusCode::OK, "{archived:?}");
    wait_for_listed_stage(&by, &org, "?archived=true", &lead, "abandoned");

    let unarchived = by.post(
        &format!("/v1/orgs/{org}/leads/unarchive"),
        json!({ "leads": [JANE_DOE] }),
    );
    assert_eq!(unarchived.status, StatusCode::OK, "{unarchived:?}");
    wait_for_listed_stage(&by, &org, "", &lead, "warm");
    assert_eq!(
        list_moves(&by.read_lead_stage(&org, &lead)),
        [
            "none → new",
            // The owner's comment, a write of its own before the lead's answers.
            "new → warming",
            "warming → warm",
            "warm → abandoned",
            "abandoned → warm"
        ]
    );
}

/// The cron sweeps every org's stages: one decided a moment ago, with nothing new, stays as it
/// is, with no move written.
fn sweeps_the_stages_on_the_cron_without_moving_a_fresh_one(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let by = test.by(&jane);
    let lead = by.add_lead(&org, "jane-doe");
    wait_for_listed_stage(&by, &org, "", &lead, "new");

    // As Cloudflare runs it every 10 minutes (wrangler.jsonc's `triggers`).
    let fired =
        reqwest::blocking::get(format!("{}/__scheduled?cron=*/10+*+*+*+*", test.api.base()))
            .expect("the cron fires");

    assert!(fired.status().is_success(), "{fired:?}");
    assert_eq!(list_moves(&by.read_lead_stage(&org, &lead)), ["none → new"]);
}

/// Analytics count the owner's leads by the stage each was in when the period began and the one
/// it is in now: a lead warmed since then moved from new; over all time, from no stage at all.
fn counts_the_stage_moves_since_a_moment(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let by = test.by(&jane);
    let lead = by.add_lead(&org, "jane-doe");
    assert_eq!(by.read_lead_stage(&org, &lead)["stage"], "new");
    // A moment between its first stage and the next, kept apart from both.
    thread::sleep(Duration::from_millis(5));
    let between_ms = read_now_ms();
    thread::sleep(Duration::from_millis(5));
    make_answered_comment(&by, &org, &lead, 0);
    assert_eq!(by.read_lead_stage(&org, &lead)["stage"], "warm");

    let since_between = by.get(&format!(
        "/v1/orgs/{org}/analytics/engagement?since={between_ms}"
    ));
    let since_ever = by.get(&format!("/v1/orgs/{org}/analytics/engagement?since=0"));

    assert_eq!(since_between.status, StatusCode::OK, "{since_between:?}");
    assert_eq!(
        since_between.body["stageMoves"],
        json!([{ "fromStage": "new", "toStage": "warm", "leads": 1 }])
    );
    assert_eq!(
        since_ever.body["stageMoves"],
        json!([{ "fromStage": null, "toStage": "warm", "leads": 1 }])
    );
}

fn main() {
    support::people::run(
        37,
        &tests![
            gives_a_new_lead_its_first_stage,
            warms_a_lead_who_replied_and_reacted_to_the_owner,
            moves_the_stage_by_the_newest_reading_of_the_page,
            shows_another_members_connection_without_counting_it,
            moves_a_connected_lead_by_its_marks,
            previews_and_saves_the_stage_settings,
            lists_the_leads_by_their_stage,
            decides_the_undecided_before_listing,
            refreshes_every_leads_stage_for_an_admin,
            refreshes_a_stage_after_each_write_that_moves_it,
            sweeps_the_stages_on_the_cron_without_moving_a_fresh_one,
            counts_the_stage_moves_since_a_moment,
        ],
    );
}
