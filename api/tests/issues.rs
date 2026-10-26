//! The issues and their labels (src/issues/), over HTTP on the real build (packages/testing):
//! issues numbered per org and never renumbered, made in the backlog, changed field by field
//! and stamped as their status moves, labelled, listed in the lists' order by status, priority,
//! assignee, label and words, a page at a time; unassigned as their member leaves; and what
//! each refuses.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use reqwest::StatusCode;
use serde_json::{Value, json};

use support::people::{As, Person, Test, text};

/// Jane's org, Acme, with Omar a member of it.
fn acme(test: &Test) -> (Person, Person, String) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    (jane, omar, org)
}

/// Adds the issue `title` to `org`, with `more` of its fields (`status`, `priority`,
/// `assigneeId`, …); the issue.
fn add_issue(by: &As<'_>, org: &str, title: &str, more: Value) -> Value {
    let mut issue = json!({ "title": title });
    if let (Some(issue), Some(more)) = (issue.as_object_mut(), more.as_object()) {
        issue.extend(more.clone());
    }
    let added = by.post(&format!("/v1/orgs/{org}/issues"), issue);
    assert_eq!(added.status, StatusCode::CREATED, "{added:?}");
    added.body
}

/// The titles of `org`'s issues that `query` keeps (`"?status=open"`, or `""` for all), in the
/// lists' order, on one page.
fn titles(by: &As<'_>, org: &str, query: &str) -> Vec<String> {
    let page = by.get(&format!("/v1/orgs/{org}/issues{query}"));
    assert_eq!(page.status, StatusCode::OK, "{page:?}");
    page.body["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|issue| text(&issue["title"]))
        .collect()
}

/// An org's issues are numbered from 1, made in the backlog with no priority unless given
/// others, and found by their number as by their id; a number is never given again, even once
/// its issue is removed. Any member sees them, someone outside the org none.
fn numbers_issues_and_makes_them_in_the_backlog(test: &Test) {
    let (jane, omar, org) = acme(test);
    let lina = test.person("lina");
    let issues = format!("/v1/orgs/{org}/issues");

    let first = add_issue(&test.by(&jane), &org, " Draft the hiring post ", json!({}));
    assert_eq!(first["number"], 1);
    assert_eq!(first["title"], "Draft the hiring post");
    assert_eq!(first["status"], "backlog");
    assert_eq!(first["priority"], "none");
    assert_eq!(first["assigneeId"], Value::Null);
    assert_eq!(first["description"], Value::Null);
    assert_eq!(first["createdBy"], json!(jane.id));
    assert_eq!(first["labels"], json!([]));
    let second = add_issue(&test.by(&omar), &org, "Pick a picture", json!({}));
    assert_eq!(second["number"], 2);

    let by_number = test.by(&omar).get(&format!("{issues}/2"));
    assert_eq!(by_number.status, StatusCode::OK, "{by_number:?}");
    assert_eq!(by_number.body["id"], second["id"]);
    let id = text(&first["id"]);
    assert_eq!(test.by(&omar).get(&format!("{issues}/{id}")).body, first);

    assert_eq!(
        test.by(&jane).delete(&format!("{issues}/2")).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&jane).get(&format!("{issues}/2")).status,
        StatusCode::NOT_FOUND
    );
    let third = add_issue(&test.by(&jane), &org, "Post it", json!({}));
    assert_eq!(third["number"], 3, "2 is never given again");

    // Another org counts from 1 on its own.
    let globex = test.by(&lina).org("Globex");
    assert_eq!(
        add_issue(&test.by(&lina), &globex, "Theirs", json!({}))["number"],
        1
    );
    assert_eq!(test.by(&lina).get(&issues).status, StatusCode::NOT_FOUND);
    assert_eq!(
        test.by(&lina).get(&format!("{issues}/{id}")).status,
        StatusCode::NOT_FOUND
    );
}

/// An issue changes field by field, what a change leaves out staying; null (or a blank
/// description) takes off a description, an assignee or a due day. Its status stamps it: first
/// started in progress, completed while done, no longer once open again.
fn changes_an_issue_and_stamps_its_status(test: &Test) {
    let (jane, omar, org) = acme(test);
    let issue = add_issue(
        &test.by(&jane),
        &org,
        "Draft the hiring post",
        json!({ "description": " - why\n- how ", "status": "todo", "priority": "high",
                "assigneeId": omar.id, "dueOn": "2026-11-02" }),
    );
    assert_eq!(issue["description"], "- why\n- how");
    assert_eq!(issue["assigneeId"], json!(omar.id));
    assert_eq!(issue["dueOn"], "2026-11-02");
    assert_eq!(issue["startedAt"], Value::Null);
    let path = format!("/v1/orgs/{org}/issues/{}", issue["number"]);
    let change = |body: Value| {
        let changed = test.by(&omar).put(&path, body);
        assert_eq!(changed.status, StatusCode::OK, "{changed:?}");
        changed.body
    };

    let started = change(json!({ "status": "in-progress" }));
    assert!(started["startedAt"].is_number());
    assert_eq!(started["completedAt"], Value::Null);
    assert_eq!(started["priority"], "high", "kept");
    assert_eq!(started["assigneeId"], json!(omar.id), "kept");
    let done = change(json!({ "status": "done" }));
    assert_eq!(done["startedAt"], started["startedAt"]);
    assert!(done["completedAt"].is_number());
    let canceled = change(json!({ "status": "canceled" }));
    assert_eq!(
        canceled["completedAt"], done["completedAt"],
        "the first close"
    );
    let reopened = change(json!({ "status": "todo" }));
    assert_eq!(reopened["completedAt"], Value::Null);
    assert_eq!(reopened["startedAt"], started["startedAt"], "begun once");

    let changed = change(
        json!({ "title": "Draft the hiring series", "priority": "urgent",
                                 "assigneeId": jane.id }),
    );
    assert_eq!(changed["title"], "Draft the hiring series");
    assert_eq!(changed["priority"], "urgent");
    assert_eq!(changed["assigneeId"], json!(jane.id));
    assert_eq!(changed["description"], "- why\n- how", "kept");

    let cleared = change(json!({ "description": "  ", "assigneeId": null, "dueOn": null }));
    assert_eq!(cleared["description"], Value::Null);
    assert_eq!(cleared["assigneeId"], Value::Null);
    assert_eq!(cleared["dueOn"], Value::Null);
    assert_eq!(cleared["title"], "Draft the hiring series", "kept");
    assert_eq!(
        change(json!({ "description": "Again" }))["description"],
        "Again"
    );
    assert_eq!(
        change(json!({ "description": null }))["description"],
        Value::Null
    );
}

/// An issue takes the org's labels, each once, and is found by them; a label renamed shows
/// renamed, and removed, leaves the issue.
fn labels_issues_and_finds_them_by_label(test: &Test) {
    let (jane, omar, org) = acme(test);
    let labels = format!("/v1/orgs/{org}/issue-labels");
    let bug = test.by(&jane).post(&labels, json!({ "name": " Bug " }));
    assert_eq!(bug.status, StatusCode::CREATED, "{bug:?}");
    assert_eq!(bug.body["name"], "Bug");
    let bug = text(&bug.body["id"]);
    assert_eq!(
        test.by(&omar)
            .post(&labels, json!({ "name": "bug" }))
            .status,
        StatusCode::CONFLICT
    );
    let design = text(
        &test
            .by(&omar)
            .post(&labels, json!({ "name": "Design" }))
            .body["id"],
    );
    let listed = test.by(&omar).get(&labels);
    assert_eq!(listed.body["labels"].as_array().unwrap().len(), 2);

    let issue = add_issue(
        &test.by(&jane),
        &org,
        "The form breaks",
        json!({ "labelIds": [design, bug] }),
    );
    add_issue(
        &test.by(&jane),
        &org,
        "A new logo",
        json!({ "labelIds": [design] }),
    );
    let names: Vec<String> = issue["labels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|label| text(&label["name"]))
        .collect();
    assert_eq!(names, ["Bug", "Design"]);
    assert_eq!(
        titles(&test.by(&omar), &org, &format!("?label={bug}")),
        ["The form breaks"]
    );

    let renamed = test
        .by(&omar)
        .put(&format!("{labels}/{bug}"), json!({ "name": "Bugs" }));
    assert_eq!(renamed.status, StatusCode::OK, "{renamed:?}");
    assert_eq!(
        test.by(&omar)
            .put(&format!("{labels}/{bug}"), json!({ "name": "design" }))
            .status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        test.by(&jane).delete(&format!("{labels}/{design}")).status,
        StatusCode::NO_CONTENT
    );
    let path = format!("/v1/orgs/{org}/issues/{}", issue["number"]);
    let left = test.by(&jane).get(&path);
    assert_eq!(left.body["labels"][0]["name"], "Bugs");
    assert_eq!(left.body["labels"].as_array().unwrap().len(), 1);

    let unlabelled = test.by(&omar).put(&path, json!({ "labelIds": [] }));
    assert_eq!(unlabelled.status, StatusCode::OK, "{unlabelled:?}");
    assert_eq!(unlabelled.body["labels"], json!([]));
}

/// The lists go by status (the backlog first, the closed last), then priority (urgent first,
/// none last), kept to statuses or their sets, priorities, whose they are, and words.
fn lists_issues_by_status_priority_assignee_and_words(test: &Test) {
    let (jane, omar, org) = acme(test);
    let by = test.by(&jane);
    add_issue(&by, &org, "Plan the launch", json!({ "status": "todo" }));
    add_issue(
        &by,
        &org,
        "Fix the form",
        json!({ "priority": "urgent", "assigneeId": omar.id }),
    );
    add_issue(
        &by,
        &org,
        "Write the launch post",
        json!({ "status": "todo", "priority": "urgent", "assigneeId": jane.id,
                "description": "For LinkedIn and X" }),
    );
    add_issue(
        &by,
        &org,
        "Ship the beta",
        json!({ "status": "done", "priority": "high" }),
    );
    add_issue(&by, &org, "Rename the app", json!({ "status": "canceled" }));

    assert_eq!(
        titles(&by, &org, ""),
        [
            "Fix the form",
            "Write the launch post",
            "Plan the launch",
            "Ship the beta",
            "Rename the app"
        ]
    );
    assert_eq!(titles(&by, &org, "?status=backlog"), ["Fix the form"]);
    assert_eq!(
        titles(&by, &org, "?status=todo,in-progress,in-review"),
        ["Write the launch post", "Plan the launch"]
    );
    assert_eq!(
        titles(&by, &org, "?status=closed"),
        ["Ship the beta", "Rename the app"]
    );
    assert_eq!(
        titles(&by, &org, "?priority=urgent,high&status=open"),
        ["Fix the form", "Write the launch post"]
    );
    assert_eq!(titles(&by, &org, "?assignee=me"), ["Write the launch post"]);
    assert_eq!(
        titles(&test.by(&omar), &org, "?assignee=me&status=open"),
        ["Fix the form"]
    );
    assert_eq!(
        titles(&by, &org, &format!("?assignee={}", omar.id)),
        ["Fix the form"]
    );
    assert_eq!(
        titles(&by, &org, "?assignee=none"),
        ["Plan the launch", "Ship the beta", "Rename the app"]
    );
    assert_eq!(
        titles(&by, &org, "?search=LAUNCH%20linkedin"),
        ["Write the launch post"],
        "every word, in the title or the description"
    );
}

/// The issues come a page at a time, each from the previous page's `next`, none missed or
/// repeated, `next` null after the last.
fn pages_through_the_issues(test: &Test) {
    let (jane, _, org) = acme(test);
    for title in ["a", "b", "c", "d", "e"] {
        add_issue(&test.by(&jane), &org, title, json!({}));
    }
    let all = titles(&test.by(&jane), &org, "");

    let mut seen = Vec::new();
    let mut from: Option<String> = None;
    loop {
        let query = match &from {
            Some(from) => format!("?limit=2&from={from}"),
            None => "?limit=2".to_string(),
        };
        let page = test.by(&jane).get(&format!("/v1/orgs/{org}/issues{query}"));
        assert_eq!(page.status, StatusCode::OK, "{page:?}");
        let issues = page.body["issues"].as_array().unwrap().clone();
        assert!(issues.len() <= 2);
        seen.extend(issues.iter().map(|issue| text(&issue["title"])));
        match page.body["next"].as_str() {
            Some(next) => from = Some(next.to_string()),
            None => break,
        }
    }
    assert_eq!(seen, all);
    assert_eq!(seen.len(), 5);
}

/// A member who leaves the org has their issues unassigned; the last admin, who can't leave,
/// keeps theirs.
fn unassigns_a_member_who_leaves(test: &Test) {
    let (jane, omar, org) = acme(test);
    let theirs = add_issue(
        &test.by(&jane),
        &org,
        "Omar's",
        json!({ "assigneeId": omar.id }),
    );
    let hers = add_issue(
        &test.by(&jane),
        &org,
        "Jane's",
        json!({ "assigneeId": jane.id }),
    );
    let issue = |issue: &Value| {
        test.by(&jane)
            .get(&format!("/v1/orgs/{org}/issues/{}", issue["number"]))
            .body
    };

    assert_eq!(
        test.by(&jane)
            .delete(&format!("/v1/orgs/{org}/members/{}", jane.id))
            .status,
        StatusCode::CONFLICT,
        "the last admin"
    );
    assert_eq!(issue(&hers)["assigneeId"], json!(jane.id));
    assert_eq!(
        test.by(&omar)
            .delete(&format!("/v1/orgs/{org}/members/{}", omar.id))
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(issue(&theirs)["assigneeId"], Value::Null);
    assert_eq!(issue(&hers)["assigneeId"], json!(jane.id));
}

/// What isn't an issue is refused, with a 400 saying why; one that isn't there, a 404.
fn refuses_what_is_not_an_issue(test: &Test) {
    let (jane, _, org) = acme(test);
    let lina = test.person("lina");
    let globex = test.by(&lina).org("Globex");
    let theirs = test.by(&lina).post(
        &format!("/v1/orgs/{globex}/issue-labels"),
        json!({ "name": "Bug" }),
    );
    let theirs = text(&theirs.body["id"]);
    let issues = format!("/v1/orgs/{org}/issues");
    let refused = |body: Value| test.by(&jane).post(&issues, body).status;

    assert_eq!(refused(json!({ "title": "  " })), StatusCode::BAD_REQUEST);
    assert_eq!(
        refused(json!({ "title": "Two\nlines" })),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        refused(json!({ "title": "x".repeat(256) })),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        refused(json!({ "title": "a", "description": "x".repeat(20_001) })),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        refused(json!({ "title": "a", "status": "in_progress" })),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        refused(json!({ "title": "a", "dueOn": "2026-02-30" })),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        refused(json!({ "title": "a", "assigneeId": lina.id })),
        StatusCode::BAD_REQUEST,
        "not a member"
    );
    assert_eq!(
        refused(json!({ "title": "a", "labelIds": [theirs] })),
        StatusCode::BAD_REQUEST,
        "Globex's label"
    );
    assert_eq!(
        refused(json!({ "title": "a", "projectId": "p" })),
        StatusCode::BAD_REQUEST,
        "no such field yet"
    );
    assert_eq!(
        test.by(&jane).get(&format!("{issues}?status=doing")).status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        test.by(&jane).get(&format!("{issues}?priority=p1")).status,
        StatusCode::BAD_REQUEST
    );

    let issue = add_issue(&test.by(&jane), &org, "a", json!({}));
    let path = format!("{issues}/{}", issue["number"]);
    assert_eq!(
        test.by(&jane).put(&path, json!({ "title": "" })).status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        test.by(&jane)
            .put(&path, json!({ "dueOn": "2 Nov" }))
            .status,
        StatusCode::BAD_REQUEST
    );
    for missing in ["999", "no-such-issue"] {
        let path = format!("{issues}/{missing}");
        assert_eq!(test.by(&jane).get(&path).status, StatusCode::NOT_FOUND);
        assert_eq!(
            test.by(&jane).put(&path, json!({ "title": "a" })).status,
            StatusCode::NOT_FOUND
        );
        assert_eq!(test.by(&jane).delete(&path).status, StatusCode::NOT_FOUND);
    }
    assert_eq!(
        test.by(&jane)
            .delete(&format!("/v1/orgs/{org}/issue-labels/no-such-label"))
            .status,
        StatusCode::NOT_FOUND
    );
}

/// An issue goes under another of its org, named by its number or id: the parent shows on it, its
/// sub-issues' progress on the parent (done of all but the canceled), and the lists keep to a
/// parent's sub-issues or the top-level ones. Never in a loop, never under another org's, never
/// more than 5 levels deep; removing a parent leaves its sub-issues at the top.
fn nests_sub_issues_without_loops(test: &Test) {
    let (jane, _, org) = acme(test);
    let lina = test.person("lina");
    let by = test.by(&jane);
    let issues = format!("/v1/orgs/{org}/issues");
    let launch = add_issue(&by, &org, "Launch the hiring series", json!({}));
    let draft = add_issue(&by, &org, "Draft the post", json!({ "parentId": "1" }));
    let picture = add_issue(
        &by,
        &org,
        "Pick a picture",
        json!({ "parentId": launch["id"] }),
    );
    let caption = add_issue(&by, &org, "Write the caption", json!({ "parentId": "2" }));
    assert_eq!(draft["parent"]["number"], 1);
    assert_eq!(draft["parent"]["title"], "Launch the hiring series");
    assert_eq!(picture["parent"]["id"], launch["id"]);
    assert_eq!(launch["parent"], Value::Null);

    // Progress: done of all but the canceled.
    let set = |issue: &str, body: Value| by.put(&format!("{issues}/{issue}"), body);
    assert_eq!(set("2", json!({ "status": "done" })).status, StatusCode::OK);
    assert_eq!(
        set("3", json!({ "status": "canceled" })).status,
        StatusCode::OK
    );
    let parent = by.get(&format!("{issues}/1"));
    assert_eq!(parent.body["subIssues"], json!({ "done": 1, "total": 1 }));

    assert_eq!(
        titles(&by, &org, "?parent=1"),
        ["Draft the post", "Pick a picture"]
    );
    assert_eq!(
        titles(
            &by,
            &org,
            &format!("?parent={}", draft["id"].as_str().unwrap())
        ),
        ["Write the caption"]
    );
    assert_eq!(
        titles(&by, &org, "?parent=none"),
        ["Launch the hiring series"]
    );

    // Loops: under itself, or under its own sub-issue's sub-issue.
    let under_itself = set("1", json!({ "parentId": "1" }));
    assert_eq!(under_itself.status, StatusCode::BAD_REQUEST);
    let looped = set("1", json!({ "parentId": "4" }));
    assert_eq!(looped.status, StatusCode::BAD_REQUEST);
    assert_eq!(looped.body["error"], "#4 is already under #1.");
    assert_eq!(
        set("1", json!({ "parentId": "999" })).status,
        StatusCode::BAD_REQUEST,
        "no such issue"
    );
    let globex = test.by(&lina).org("Globex");
    let theirs = add_issue(&test.by(&lina), &globex, "Theirs", json!({}));
    assert_eq!(
        set("1", json!({ "parentId": theirs["id"] })).status,
        StatusCode::BAD_REQUEST,
        "another org's"
    );

    // Five levels: #1 › #2 › #4 › #5 › #6, then none under #6.
    add_issue(
        &by,
        &org,
        "Level four",
        json!({ "parentId": caption["id"] }),
    );
    add_issue(&by, &org, "Level five", json!({ "parentId": "5" }));
    let sixth = by.post(&issues, json!({ "title": "Level six", "parentId": "6" }));
    assert_eq!(sixth.status, StatusCode::BAD_REQUEST, "{sixth:?}");
    assert_eq!(sixth.body["error"], "A tree of issues is at most 5 deep.");

    // Taken off its parent, and its parent removed.
    let top = set("3", json!({ "parentId": null }));
    assert_eq!(top.body["parent"], Value::Null);
    assert_eq!(
        by.delete(&format!("{issues}/1")).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(by.get(&format!("{issues}/2")).body["parent"], Value::Null);
    assert_eq!(by.get(&format!("{issues}/4")).body["parent"]["number"], 2);
}

/// Members comment on an issue, its thread oldest first, a page at a time; only a comment's writer
/// edits it, its writer or an admin removes it; someone outside the org sees none.
fn comments_on_an_issue(test: &Test) {
    let (jane, omar, org) = acme(test);
    let lina = test.person("lina");
    let issue = add_issue(&test.by(&jane), &org, "Draft the hiring post", json!({}));
    let thread = format!("/v1/orgs/{org}/issues/{}/comments", issue["number"]);
    let write = |by: &Person, body: &str| test.by(by).post(&thread, json!({ "body": body }));

    let first = write(&jane, " Start with why. ");
    assert_eq!(first.status, StatusCode::CREATED, "{first:?}");
    assert_eq!(first.body["body"], "Start with why.");
    assert_eq!(first.body["createdBy"], json!(jane.id));
    assert_eq!(first.body["issueId"], issue["id"]);
    let second = write(&omar, "Agreed — and a picture?");
    assert_eq!(second.status, StatusCode::CREATED);
    assert_eq!(write(&omar, "  ").status, StatusCode::BAD_REQUEST);

    // Oldest first, a page at a time.
    let page = test.by(&omar).get(&format!("{thread}?limit=1"));
    assert_eq!(page.body["comments"][0]["body"], "Start with why.");
    let next = text(&page.body["next"]);
    let rest = test.by(&omar).get(&format!("{thread}?limit=1&from={next}"));
    assert_eq!(rest.body["comments"][0]["body"], "Agreed — and a picture?");
    assert_eq!(rest.body["next"], Value::Null);

    // Only its writer edits it.
    let jane_s = format!("/v1/orgs/{org}/issue-comments/{}", text(&first.body["id"]));
    let omar_s = format!("/v1/orgs/{org}/issue-comments/{}", text(&second.body["id"]));
    assert_eq!(
        test.by(&omar)
            .put(&jane_s, json!({ "body": "Mine now" }))
            .status,
        StatusCode::FORBIDDEN
    );
    let edited = test
        .by(&jane)
        .put(&jane_s, json!({ "body": "Start with why, then how." }));
    assert_eq!(edited.status, StatusCode::OK, "{edited:?}");
    assert_eq!(edited.body["body"], "Start with why, then how.");

    // Its writer or an admin removes it: Omar not Jane's, Jane (admin) Omar's.
    assert_eq!(test.by(&omar).delete(&jane_s).status, StatusCode::FORBIDDEN);
    assert_eq!(
        test.by(&jane).delete(&omar_s).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(test.by(&jane).delete(&omar_s).status, StatusCode::NOT_FOUND);

    assert_eq!(test.by(&lina).get(&thread).status, StatusCode::NOT_FOUND);
    assert_eq!(
        test.by(&jane)
            .get(&format!("/v1/orgs/{org}/issues/999/comments"))
            .status,
        StatusCode::NOT_FOUND
    );

    // The issue removed, its thread goes with it.
    let issue_path = format!("/v1/orgs/{org}/issues/{}", issue["number"]);
    assert_eq!(
        test.by(&jane).delete(&issue_path).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(test.by(&jane).delete(&jane_s).status, StatusCode::NOT_FOUND);
}

/// Replies: a comment answers one opening a thread on the same issue, one level deep; a page holds
/// threads, each with its replies oldest first; a reply to a reply, to another issue's comment or
/// to none is refused; removing the thread's opener removes its replies.
fn replies_in_a_thread(test: &Test) {
    let (jane, omar, org) = acme(test);
    let issue = add_issue(&test.by(&jane), &org, "Draft the hiring post", json!({}));
    let other = add_issue(&test.by(&jane), &org, "Pick a picture", json!({}));
    let thread = format!("/v1/orgs/{org}/issues/{}/comments", issue["number"]);
    let elsewhere = format!("/v1/orgs/{org}/issues/{}/comments", other["number"]);
    let write = |by: &Person, path: &str, body: Value| test.by(by).post(path, body);

    let opener = write(&jane, &thread, json!({ "body": "Start with why." }));
    assert_eq!(opener.body["parentId"], Value::Null);
    let opener_id = text(&opener.body["id"]);
    let reply = write(
        &omar,
        &thread,
        json!({ "body": "Agreed.", "replyTo": opener_id }),
    );
    assert_eq!(reply.status, StatusCode::CREATED, "{reply:?}");
    assert_eq!(reply.body["parentId"], json!(opener_id));
    write(
        &jane,
        &thread,
        json!({ "body": "And a picture.", "replyTo": opener_id }),
    );
    write(&omar, &thread, json!({ "body": "A thread of its own." }));

    // A page holds threads, each with its replies, oldest first.
    let page = test.by(&omar).get(&thread);
    let threads = page.body["comments"].as_array().unwrap();
    assert_eq!(threads.len(), 2, "{page:?}");
    let replies = threads[0]["replies"].as_array().unwrap();
    let said: Vec<String> = replies.iter().map(|each| text(&each["body"])).collect();
    assert_eq!(said, ["Agreed.", "And a picture."]);
    assert_eq!(threads[1]["replies"], json!([]));

    // One level deep, on its own issue, to a comment there is.
    let reply_id = text(&reply.body["id"]);
    let deeper = write(&jane, &thread, json!({ "body": "x", "replyTo": reply_id }));
    assert_eq!(deeper.status, StatusCode::BAD_REQUEST, "{deeper:?}");
    let across = write(
        &jane,
        &elsewhere,
        json!({ "body": "x", "replyTo": opener_id }),
    );
    assert_eq!(across.status, StatusCode::BAD_REQUEST, "{across:?}");
    let nowhere = write(&jane, &thread, json!({ "body": "x", "replyTo": "nothing" }));
    assert_eq!(nowhere.status, StatusCode::NOT_FOUND);

    // The opener removed, its replies go with it.
    let opener_path = format!("/v1/orgs/{org}/issue-comments/{opener_id}");
    assert_eq!(
        test.by(&jane).delete(&opener_path).status,
        StatusCode::NO_CONTENT
    );
    let left = test.by(&jane).get(&thread);
    assert_eq!(left.body["comments"].as_array().map(Vec::len), Some(1));
    let reply_path = format!("/v1/orgs/{org}/issue-comments/{reply_id}");
    assert_eq!(
        test.by(&omar).delete(&reply_path).status,
        StatusCode::NOT_FOUND
    );
}

/// Projects: made planned unless given a status, named once whatever the case, never ending before
/// they start; issues belong to one, which shows how far they are; the lists keep to a project's
/// issues or those of none. A lead who leaves the org leads it no more; a project removed leaves
/// its issues, belonging to none.
fn runs_projects_and_their_issues(test: &Test) {
    let (jane, omar, org) = acme(test);
    let lina = test.person("lina");
    let by = test.by(&jane);
    let projects = format!("/v1/orgs/{org}/projects");

    let made = by.post(
        &projects,
        json!({ "name": " Hiring series ", "summary": "Five posts", "leadId": omar.id,
                "startOn": "2026-11-02", "targetOn": "2026-12-18" }),
    );
    assert_eq!(made.status, StatusCode::CREATED, "{made:?}");
    assert_eq!(made.body["name"], "Hiring series");
    assert_eq!(made.body["status"], "planned");
    assert_eq!(made.body["issues"], json!({ "done": 0, "total": 0 }));
    let id = text(&made.body["id"]);
    let project = format!("{projects}/{id}");
    let refused = |body: Value| by.post(&projects, body).status;
    assert_eq!(
        refused(json!({ "name": "hiring SERIES" })),
        StatusCode::CONFLICT
    );
    assert_eq!(
        refused(json!({ "name": "Launch", "startOn": "2026-11-02", "targetOn": "2026-11-01" })),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        refused(json!({ "name": "Launch", "leadId": lina.id })),
        StatusCode::BAD_REQUEST,
        "not a member"
    );
    let launch = by.post(
        &projects,
        json!({ "name": "Launch", "status": "in-progress" }),
    );
    assert_eq!(launch.status, StatusCode::CREATED);

    // Its issues, and how far they are.
    let draft = add_issue(&by, &org, "Draft the post", json!({ "projectId": id }));
    assert_eq!(draft["project"]["name"], "Hiring series");
    add_issue(
        &by,
        &org,
        "Pick a picture",
        json!({ "projectId": id, "status": "done" }),
    );
    add_issue(&by, &org, "Not in it", json!({}));
    assert_eq!(
        by.get(&project).body["issues"],
        json!({ "done": 1, "total": 2 })
    );
    assert_eq!(
        titles(&by, &org, &format!("?project={id}")),
        ["Draft the post", "Pick a picture"]
    );
    assert_eq!(titles(&by, &org, "?project=none"), ["Not in it"]);
    let moved = by.put(
        &format!("/v1/orgs/{org}/issues/3"),
        json!({ "projectId": "no-such-project" }),
    );
    assert_eq!(moved.status, StatusCode::BAD_REQUEST);

    // Changed, its dates checked as they will stand.
    let renamed = by.put(
        &project,
        json!({ "name": "Hiring", "status": "in-progress" }),
    );
    assert_eq!(renamed.status, StatusCode::OK, "{renamed:?}");
    assert_eq!(renamed.body["summary"], "Five posts", "kept");
    assert_eq!(
        by.put(&project, json!({ "targetOn": "2026-11-01" })).status,
        StatusCode::BAD_REQUEST,
        "before its start"
    );
    assert_eq!(
        by.put(&project, json!({ "name": "launch" })).status,
        StatusCode::CONFLICT
    );
    let cleared = by.put(&project, json!({ "summary": null, "startOn": null }));
    assert_eq!(cleared.body["summary"], Value::Null);
    assert_eq!(cleared.body["startOn"], Value::Null);

    // Kept to statuses, by status then name.
    let listed = by.get(&format!("{projects}?status=in-progress"));
    let names: Vec<String> = listed.body["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|each| text(&each["name"]))
        .collect();
    assert_eq!(names, ["Hiring", "Launch"]);
    assert_eq!(test.by(&lina).get(&projects).status, StatusCode::NOT_FOUND);

    // Its lead leaves; then it goes, its issues staying.
    assert_eq!(
        test.by(&omar)
            .delete(&format!("/v1/orgs/{org}/members/{}", omar.id))
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(by.get(&project).body["leadId"], Value::Null);
    assert_eq!(by.delete(&project).status, StatusCode::NO_CONTENT);
    assert_eq!(
        by.get(&format!("/v1/orgs/{org}/issues/1")).body["project"],
        Value::Null
    );
}

/// An issue carries out the org's ideas: each named on it by its first line, the issues named on
/// each idea with their status and assignee; linked again in another set, those it keeps stay in
/// their order; an idea removed leaves the issue.
fn links_ideas_to_the_issues_that_carry_them_out(test: &Test) {
    let (jane, omar, org) = acme(test);
    let lina = test.person("lina");
    let by = test.by(&jane);
    let idea = |body: &str| {
        let added = by.post(&format!("/v1/orgs/{org}/ideas"), json!({ "body": body }));
        assert_eq!(added.status, StatusCode::CREATED, "{added:?}");
        text(&added.body["id"])
    };
    let hiring = idea("## Why we hire slowly\n\n- one bad hire costs a year");
    let customers = idea("Our first 100 customers");

    let issue = add_issue(
        &by,
        &org,
        "Draft the hiring post",
        json!({ "ideaIds": [hiring], "assigneeId": omar.id, "status": "in-progress" }),
    );
    assert_eq!(
        issue["ideas"],
        json!([{ "id": hiring, "title": "Why we hire slowly" }])
    );
    let shown = by.get(&format!("/v1/orgs/{org}/ideas/{hiring}"));
    assert_eq!(
        shown.body["issues"],
        json!([{ "id": issue["id"], "number": 1, "title": "Draft the hiring post",
                 "status": "in-progress", "assigneeId": omar.id }])
    );

    // Linked again: the one kept stays first.
    let path = format!("/v1/orgs/{org}/issues/1");
    let both = by.put(&path, json!({ "ideaIds": [customers, hiring] }));
    assert_eq!(both.status, StatusCode::OK, "{both:?}");
    let titles: Vec<String> = both.body["ideas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|each| text(&each["title"]))
        .collect();
    assert_eq!(titles, ["Why we hire slowly", "Our first 100 customers"]);
    assert_eq!(
        by.put(&path, json!({ "ideaIds": [customers] })).status,
        StatusCode::OK
    );
    let unlinked = by.get(&format!("/v1/orgs/{org}/ideas/{hiring}"));
    assert_eq!(unlinked.body["issues"], json!([]));

    // Refused: no such idea, one twice, another org's.
    let theirs = test.by(&lina).org("Globex");
    let their_idea = test.by(&lina).post(
        &format!("/v1/orgs/{theirs}/ideas"),
        json!({ "body": "Theirs" }),
    );
    let their_idea = text(&their_idea.body["id"]);
    for ideas in [
        json!(["no-such-idea"]),
        json!([hiring, hiring]),
        json!([their_idea]),
    ] {
        assert_eq!(
            by.put(&path, json!({ "ideaIds": ideas })).status,
            StatusCode::BAD_REQUEST
        );
    }

    // The idea removed, the issue stays, with none.
    assert_eq!(
        by.delete(&format!("/v1/orgs/{org}/ideas/{customers}"))
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(by.get(&path).body["ideas"], json!([]));
}

fn main() {
    support::people::run(
        25,
        &tests![
            numbers_issues_and_makes_them_in_the_backlog,
            changes_an_issue_and_stamps_its_status,
            labels_issues_and_finds_them_by_label,
            lists_issues_by_status_priority_assignee_and_words,
            pages_through_the_issues,
            unassigns_a_member_who_leaves,
            refuses_what_is_not_an_issue,
            nests_sub_issues_without_loops,
            comments_on_an_issue,
            replies_in_a_thread,
            runs_projects_and_their_issues,
            links_ideas_to_the_issues_that_carry_them_out,
        ],
    );
}
