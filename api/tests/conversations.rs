//! Chat's conversation routes (src/conversations/, docs/chat.md §2), called over HTTP on the real
//! build (packages/testing): `#general` made with each org and joined by each member, channels
//! made, browsed, joined, left, renamed, archived and given members, and DMs opened, each seen
//! only by whom it should be.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::Answer;
use support::people::{As, Person, Test, text};

/// What these tests ask the API, as one person (an extension of `As`, which lives in
/// xsocial-testing).
trait Chatting {
    fn make_channel(&self, org: &str, channel: Value) -> Answer;
    fn list_joined_conversations(&self, org: &str) -> Vec<Value>;
    fn list_browsable_channel_names(&self, org: &str) -> Vec<String>;
    fn read_conversation(&self, org: &str, conversation: &str) -> Answer;
    fn ask_of_conversation(&self, org: &str, conversation: &str, action: &str) -> Answer;
    fn open_direct(&self, org: &str, others: &[&Person]) -> Answer;
}

impl Chatting for As<'_> {
    /// Asks to make `channel` in `org`.
    fn make_channel(&self, org: &str, channel: Value) -> Answer {
        self.post(&format!("/v1/orgs/{org}/conversations/channels"), channel)
    }

    /// Lists the conversations they are in.
    fn list_joined_conversations(&self, org: &str) -> Vec<Value> {
        let answer = self.get(&format!("/v1/orgs/{org}/conversations"));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body["conversations"]
            .as_array()
            .expect("a list of conversations")
            .clone()
    }

    /// Lists the names of the channels they may browse.
    fn list_browsable_channel_names(&self, org: &str) -> Vec<String> {
        let answer = self.get(&format!("/v1/orgs/{org}/conversations/channels"));
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        answer.body["channels"]
            .as_array()
            .expect("a list of channels")
            .iter()
            .map(|channel| text(&channel["name"]))
            .collect()
    }

    /// Reads one conversation.
    fn read_conversation(&self, org: &str, conversation: &str) -> Answer {
        self.get(&format!("/v1/orgs/{org}/conversations/{conversation}"))
    }

    /// Asks `action` of a conversation: "join", "leave" or "archive".
    fn ask_of_conversation(&self, org: &str, conversation: &str, action: &str) -> Answer {
        self.post(
            &format!("/v1/orgs/{org}/conversations/{conversation}/{action}"),
            json!({}),
        )
    }

    /// Opens the DM with `others`.
    fn open_direct(&self, org: &str, others: &[&Person]) -> Answer {
        let member_ids: Vec<&str> = others.iter().map(|other| other.id.as_str()).collect();
        self.post(
            &format!("/v1/orgs/{org}/conversations/direct"),
            json!({ "members": member_ids }),
        )
    }
}

/// Brings `joiner` into `org` as a member, invited by its admin `admin`.
fn join_org(test: &Test, org: &str, admin: &Person, joiner: (&str, &Person)) {
    let (joiner_name, joiner_person) = joiner;
    let code = test
        .by(admin)
        .invite(org, &test.email(joiner_name), "member");
    let joined = test.by(joiner_person).join(&code);
    assert_eq!(joined.status, StatusCode::OK, "{joined:?}");
}

/// Reads the ids of a conversation's members, sorted, as the API answers them.
fn read_member_ids(conversation: &Value) -> Vec<String> {
    conversation["members"]
        .as_array()
        .expect("a list of members")
        .iter()
        .map(text)
        .collect()
}

/// Sorts these people's ids, as a conversation lists its members.
fn sort_ids(people: &[&Person]) -> Vec<String> {
    let mut ids: Vec<String> = people.iter().map(|person| person.id.clone()).collect();
    ids.sort();
    ids
}

/// Finds `#general` among one's conversations, and its id.
fn find_general(conversations: &[Value]) -> Value {
    conversations
        .iter()
        .find(|conversation| conversation["name"] == "general")
        .expect("#general is one's own")
        .clone()
}

/// An org is made with its `#general`, its creator in it; each member is in it as they join,
/// and stays: it is never left, renamed or archived.
fn makes_general_with_the_org_and_everyone_in_it(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");

    let general = find_general(&test.by(&jane).list_joined_conversations(&org));
    assert_eq!(general["kind"], "channel");
    assert_eq!(general["access"], "public");
    assert_eq!(read_member_ids(&general), std::slice::from_ref(&jane.id));

    join_org(test, &org, &jane, ("omar", &omar));
    let general = find_general(&test.by(&omar).list_joined_conversations(&org));
    assert_eq!(read_member_ids(&general), sort_ids(&[&jane, &omar]));

    let general_id = text(&general["id"]);
    for action in ["leave", "archive"] {
        let refused = test
            .by(&omar)
            .ask_of_conversation(&org, &general_id, action);
        assert_eq!(
            refused.status,
            StatusCode::CONFLICT,
            "{action}: {refused:?}"
        );
    }
    let renamed = test.by(&jane).put(
        &format!("/v1/orgs/{org}/conversations/{general_id}"),
        json!({ "name": "everyone" }),
    );
    assert_eq!(renamed.status, StatusCode::CONFLICT, "{renamed:?}");
}

/// A channel's name is made from what was typed, once in the org; anyone browses and joins a
/// public one, and only its members change it.
fn makes_a_public_channel_once_by_its_name(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    join_org(test, &org, &jane, ("omar", &omar));

    let made = test.by(&jane).make_channel(
        &org,
        json!({ "name": "Sales Team", "access": "public", "topic": " Deals " }),
    );
    assert_eq!(made.status, StatusCode::CREATED, "{made:?}");
    assert_eq!(made.body["name"], "sales-team");
    assert_eq!(made.body["topic"], "Deals");
    let channel_id = text(&made.body["id"]);

    let taken = test
        .by(&omar)
        .make_channel(&org, json!({ "name": "sales team", "access": "private" }));
    assert_eq!(taken.status, StatusCode::CONFLICT, "{taken:?}");
    let nameless = test
        .by(&omar)
        .make_channel(&org, json!({ "name": "#!", "access": "public" }));
    assert_eq!(nameless.status, StatusCode::BAD_REQUEST, "{nameless:?}");

    assert_eq!(
        test.by(&omar).list_browsable_channel_names(&org),
        ["general", "sales-team"]
    );
    let renamed_by_outsider = test.by(&omar).put(
        &format!("/v1/orgs/{org}/conversations/{channel_id}"),
        json!({ "name": "deals" }),
    );
    assert_eq!(renamed_by_outsider.status, StatusCode::FORBIDDEN);

    let joined = test
        .by(&omar)
        .ask_of_conversation(&org, &channel_id, "join");
    assert_eq!(joined.status, StatusCode::OK, "{joined:?}");
    assert_eq!(read_member_ids(&joined.body), sort_ids(&[&jane, &omar]));
    let renamed = test.by(&omar).put(
        &format!("/v1/orgs/{org}/conversations/{channel_id}"),
        json!({ "name": "Deals", "topic": "" }),
    );
    assert_eq!(renamed.status, StatusCode::OK, "{renamed:?}");
    assert_eq!(renamed.body["name"], "deals");
    assert_eq!(renamed.body["topic"], Value::Null);

    let left = test
        .by(&omar)
        .ask_of_conversation(&org, &channel_id, "leave");
    assert_eq!(left.status, StatusCode::NO_CONTENT, "{left:?}");
    let joined_names: Vec<Value> = test
        .by(&omar)
        .list_joined_conversations(&org)
        .iter()
        .map(|conversation| conversation["name"].clone())
        .collect();
    assert_eq!(joined_names, [json!("general")]);
}

/// A private channel is seen only by its members, an admin no more than anyone: one is added
/// to it, never joins it.
fn hides_a_private_channel_from_all_but_its_members(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    join_org(test, &org, &jane, ("omar", &omar));

    let made = test
        .by(&omar)
        .make_channel(&org, json!({ "name": "hiring", "access": "private" }));
    assert_eq!(made.status, StatusCode::CREATED, "{made:?}");
    let channel_id = text(&made.body["id"]);

    // Jane, the org's admin, sees none of it.
    assert_eq!(
        test.by(&jane).list_browsable_channel_names(&org),
        ["general"]
    );
    assert_eq!(
        test.by(&jane).read_conversation(&org, &channel_id).status,
        StatusCode::NOT_FOUND
    );
    for action in ["join", "archive"] {
        let refused = test
            .by(&jane)
            .ask_of_conversation(&org, &channel_id, action);
        assert_eq!(refused.status, StatusCode::NOT_FOUND, "{action}");
    }

    let added = test.by(&omar).post(
        &format!("/v1/orgs/{org}/conversations/{channel_id}/members"),
        json!({ "members": [jane.id] }),
    );
    assert_eq!(added.status, StatusCode::OK, "{added:?}");
    assert_eq!(read_member_ids(&added.body), sort_ids(&[&jane, &omar]));
    assert_eq!(
        test.by(&jane).read_conversation(&org, &channel_id).status,
        StatusCode::OK
    );
}

/// The same people always open the same DM, whoever opens it; only the org's members are in
/// one, and none leaves it.
fn opens_the_same_dm_for_the_same_people(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let lina = test.person("lina");
    let org = test.by(&jane).org("Acme");
    join_org(test, &org, &jane, ("omar", &omar));

    let opened = test.by(&jane).open_direct(&org, &[&omar]);
    assert_eq!(opened.status, StatusCode::CREATED, "{opened:?}");
    assert_eq!(opened.body["kind"], "direct");
    assert_eq!(read_member_ids(&opened.body), sort_ids(&[&jane, &omar]));
    let found = test.by(&omar).open_direct(&org, &[&jane]);
    assert_eq!(found.status, StatusCode::OK, "{found:?}");
    assert_eq!(found.body["id"], opened.body["id"]);

    let notes = test.by(&jane).open_direct(&org, &[]);
    assert_eq!(notes.status, StatusCode::CREATED, "{notes:?}");
    assert_eq!(read_member_ids(&notes.body), std::slice::from_ref(&jane.id));

    let with_outsider = test.by(&jane).open_direct(&org, &[&lina]);
    assert_eq!(with_outsider.status, StatusCode::BAD_REQUEST);
    let direct_id = text(&opened.body["id"]);
    let left = test
        .by(&omar)
        .ask_of_conversation(&org, &direct_id, "leave");
    assert_eq!(left.status, StatusCode::BAD_REQUEST, "{left:?}");
    assert_eq!(
        test.by(&lina).read_conversation(&org, &direct_id).status,
        StatusCode::NOT_FOUND,
        "lina is in no org of jane's"
    );
}

/// An archived channel is read still, written no more, and left; an admin archives a public
/// one they aren't in, a member only one they are in.
fn archives_a_channel_read_still_written_no_more(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    join_org(test, &org, &jane, ("omar", &omar));

    let made = test
        .by(&omar)
        .make_channel(&org, json!({ "name": "launch", "access": "public" }));
    let channel_id = text(&made.body["id"]);
    let other = test
        .by(&jane)
        .make_channel(&org, json!({ "name": "design", "access": "public" }));
    let other_id = text(&other.body["id"]);
    let by_outsider = test
        .by(&omar)
        .ask_of_conversation(&org, &other_id, "archive");
    assert_eq!(by_outsider.status, StatusCode::FORBIDDEN, "{by_outsider:?}");

    // Jane, an admin, archives omar's channel without being in it.
    let archived = test
        .by(&jane)
        .ask_of_conversation(&org, &channel_id, "archive");
    assert_eq!(archived.status, StatusCode::OK, "{archived:?}");
    assert!(archived.body["archivedAt"].is_number());

    assert_eq!(
        test.by(&omar).read_conversation(&org, &channel_id).status,
        StatusCode::OK
    );
    let renamed = test.by(&omar).put(
        &format!("/v1/orgs/{org}/conversations/{channel_id}"),
        json!({ "topic": "Too late" }),
    );
    assert_eq!(renamed.status, StatusCode::CONFLICT, "{renamed:?}");
    let left = test
        .by(&omar)
        .ask_of_conversation(&org, &channel_id, "leave");
    assert_eq!(left.status, StatusCode::NO_CONTENT, "{left:?}");
}

/// Someone outside the org finds no chat there at all.
fn shows_no_chat_outside_the_org(test: &Test) {
    let jane = test.person("jane");
    let lina = test.person("lina");
    let org = test.by(&jane).org("Acme");

    for path in ["conversations", "conversations/channels"] {
        let answer = test.by(&lina).get(&format!("/v1/orgs/{org}/{path}"));
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{path}");
    }
    let made = test
        .by(&lina)
        .make_channel(&org, json!({ "name": "spies", "access": "public" }));
    assert_eq!(made.status, StatusCode::NOT_FOUND);
}

fn main() {
    support::people::run(
        37,
        &tests![
            makes_general_with_the_org_and_everyone_in_it,
            makes_a_public_channel_once_by_its_name,
            hides_a_private_channel_from_all_but_its_members,
            opens_the_same_dm_for_the_same_people,
            archives_a_channel_read_still_written_no_more,
            shows_no_chat_outside_the_org,
        ],
    );
}
