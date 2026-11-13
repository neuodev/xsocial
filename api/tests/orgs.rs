//! The org routes (src/orgs.rs), called over HTTP on the real build (packages/testing): creating
//! an org, joining one with its code, members and their roles, invitations, and every refusal.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at once
//! without meeting.

use xsocial_testing::{self as support, tests};

use std::sync::Arc;

use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use support::people::{PASSWORD, Person, Test, text};

// --- Creating an org ------------------------------------------------------------------------

fn creates_an_org_its_creator_administers(test: &Test) {
    let jane = test.person("jane");

    let answer = test
        .by(&jane)
        .post("/v1/orgs", json!({ "name": "  Acme  " }));

    assert_eq!(answer.status, StatusCode::CREATED);
    assert_eq!(
        (&answer.body["name"], &answer.body["role"]),
        (&json!("Acme"), &json!("admin"))
    );
    let org = text(&answer.body["id"]);
    let orgs = test.by(&jane).get("/v1/orgs").body;
    assert_eq!(
        orgs["orgs"],
        json!([{ "id": org, "name": "Acme", "role": "admin" }])
    );
    assert_eq!(
        test.by(&jane).get(&format!("/v1/orgs/{org}")).body["role"],
        "admin"
    );
    assert_eq!(
        test.by(&jane).roles(&org),
        [(jane.id.clone(), "admin".to_string())]
    );
}

fn refuses_a_blank_or_long_org_name(test: &Test) {
    let jane = test.person("jane");

    for name in ["", "   ", &"a".repeat(101)] {
        let answer = test.by(&jane).post("/v1/orgs", json!({ "name": name }));
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{name:?}");
    }
}

fn needs_a_session_for_every_org_action(test: &Test) {
    for (method, path) in [(Method::GET, "/v1/orgs"), (Method::POST, "/v1/orgs")] {
        let answer = test.call(method, path, None, Some(json!({ "name": "Acme" })));
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{path}");
    }
}

// --- Invitations and joining ----------------------------------------------------------------

fn joins_an_org_with_its_code_shown_once(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");

    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    let joined = test.by(&omar).join(&code);

    assert!(code.len() == 5 && code.chars().all(|digit| digit.is_ascii_digit()));
    assert_eq!(joined.status, StatusCode::OK, "{joined:?}");
    assert_eq!(
        (&joined.body["id"], &joined.body["role"]),
        (&json!(org), &json!("member"))
    );
    assert_eq!(
        test.by(&omar).get("/v1/orgs").body["orgs"][0]["id"],
        json!(org)
    );
    assert_eq!(test.by(&jane).roles(&org).len(), 2);
    let open = test
        .by(&jane)
        .get(&format!("/v1/orgs/{org}/invitations"))
        .body;
    assert_eq!(open["invitations"], json!([]));
}

fn creates_an_account_in_the_org_with_its_code(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let email = format!("new-{}@example.com", test.n);
    let code = test.by(&jane).invite(&org, &email.to_uppercase(), "admin");

    let lookup = test.call(
        Method::POST,
        "/v1/invitations/lookup",
        None,
        Some(json!({ "code": code })),
    );
    let body = json!({ "code": code, "password": PASSWORD, "device": "Mac" });
    let answer = test.call(Method::POST, "/v1/accounts", None, Some(body));

    assert_eq!(
        lookup.body,
        json!({
            "email": email,
            "org": { "id": org, "name": "Acme" },
            "role": "admin",
            "hasAccount": false,
        })
    );
    assert_eq!(answer.status, StatusCode::CREATED, "{answer:?}");
    assert_eq!(answer.body["orgId"], json!(org));
    assert_eq!(answer.body["user"]["email"], json!(email));
    let roles = test.by(&jane).roles(&org);
    assert!(roles.contains(&(text(&answer.body["user"]["id"]), "admin".to_string())));
}

fn uses_an_orgs_code_once(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");

    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    test.by(&jane)
        .delete(&format!("/v1/orgs/{org}/members/{}", omar.id));
    let again = test.by(&omar).join(&code);

    assert_eq!(
        (again.status, again.body["error"].clone()),
        (StatusCode::GONE, json!("This invitation was already used."))
    );
    assert_eq!(
        test.by(&omar).get(&format!("/v1/orgs/{org}")).status,
        StatusCode::NOT_FOUND
    );
}

fn joins_only_with_a_code_made_out_to_ones_own_email(test: &Test) {
    let (jane, omar, lina) = (
        test.person("jane"),
        test.person("omar"),
        test.person("lina"),
    );
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");

    let refused = test.by(&lina).join(&code);

    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{refused:?}");
    assert_eq!(
        test.by(&omar).join(&code).status,
        StatusCode::OK,
        "the code is still open"
    );
}

fn lets_one_join_count_however_close_together_a_code_is_used(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    // Omar, signed in on four devices, uses his code on all four at once.
    let devices: Vec<Person> = (0..4)
        .map(|_| {
            let answer = test.call(
                Method::POST,
                "/v1/sessions",
                None,
                Some(json!({ "email": test.email("omar"), "password": PASSWORD, "device": "Mac" })),
            );
            Person {
                token: text(&answer.body["token"]),
                id: omar.id.clone(),
            }
        })
        .collect();
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");

    let threads: Vec<_> = devices
        .iter()
        .map(|person| {
            let (api, ip, token, code) = (
                Arc::clone(&test.api),
                test.ip(),
                person.token.clone(),
                code.clone(),
            );
            std::thread::spawn(move || {
                let body = json!({ "code": code });
                api.call(
                    Method::POST,
                    "/v1/invitations/accept",
                    &ip,
                    Some(&token),
                    Some(body),
                )
                .status
            })
        })
        .collect();
    let statuses: Vec<StatusCode> = threads
        .into_iter()
        .map(|thread| thread.join().expect("the call ran"))
        .collect();

    assert!(
        statuses.iter().all(
            |status| [StatusCode::OK, StatusCode::GONE, StatusCode::CONFLICT].contains(status)
        ),
        "{statuses:?}"
    );
    assert!(statuses.contains(&StatusCode::OK), "{statuses:?}");
    assert_eq!(test.by(&jane).roles(&org).len(), 2);
}

fn refuses_inviting_a_member_or_what_is_not_an_email(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    test.by(&omar)
        .join(&test.by(&jane).invite(&org, &test.email("omar"), "member"));
    let invite = |email: &str| {
        test.by(&jane)
            .post(
                &format!("/v1/orgs/{org}/invitations"),
                json!({ "email": email, "role": "admin" }),
            )
            .status
    };

    assert_eq!(invite(&test.email("omar")), StatusCode::CONFLICT);
    assert_eq!(invite("omar"), StatusCode::BAD_REQUEST);
}

fn refuses_an_account_code_to_join_with(test: &Test) {
    let omar = test.person("omar");

    let answer = test.by(&omar).join(&support::people::code(test.n, "lina"));

    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
}

fn refuses_an_unknown_code(test: &Test) {
    let omar = test.person("omar");

    assert_eq!(
        test.by(&omar).join("no-such-code").status,
        StatusCode::NOT_FOUND
    );
}

fn holds_back_an_ip_guessing_codes(test: &Test) {
    let guess = |code: &str| {
        test.call(
            Method::POST,
            "/v1/invitations/lookup",
            None,
            Some(json!({ "code": code })),
        )
        .status
    };

    for attempt in 0..10 {
        assert_eq!(guess(&format!("x{attempt}")), StatusCode::NOT_FOUND);
    }
    assert_eq!(
        guess(&support::people::code(test.n, "jane")),
        StatusCode::TOO_MANY_REQUESTS,
        "even the right code waits"
    );
}

fn lists_and_revokes_open_invitations(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    let first = test.by(&jane).invite(&org, &test.email("omar"), "member");
    test.by(&jane).invite(&org, &test.email("lina"), "admin");
    let path = format!("/v1/orgs/{org}/invitations");

    let open = test.by(&jane).get(&path).body["invitations"].clone();
    let listed = open.as_array().expect("a list of invitations");
    assert_eq!(listed.len(), 2);
    assert_eq!(
        listed.first().map(|one| &one["role"]),
        Some(&json!("admin")),
        "newest first"
    );
    assert!(
        listed
            .iter()
            .all(|one| one["createdBy"] == json!(format!("jane-{}@example.com", test.n)))
    );
    assert_eq!(
        listed.first().map(|one| &one["email"]),
        Some(&json!(test.email("lina")))
    );
    assert!(
        listed.iter().all(|one| one.get("code").is_none()),
        "never the code again"
    );

    let id = listed
        .last()
        .map(|one| text(&one["id"]))
        .expect("the first invitation");
    assert_eq!(
        test.by(&jane).delete(&format!("{path}/{id}")).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&jane).delete(&format!("{path}/{id}")).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&jane).get(&path).body["invitations"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    assert_eq!(test.by(&omar).join(&first).status, StatusCode::GONE);
}

fn refuses_a_role_that_does_not_exist(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");

    let answer = test.by(&jane).post(
        &format!("/v1/orgs/{org}/invitations"),
        json!({ "email": test.email("omar"), "role": "owner" }),
    );

    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
}

// --- Who may see and do what ----------------------------------------------------------------

fn hides_an_org_from_those_outside_it(test: &Test) {
    let (jane, lina) = (test.person("jane"), test.person("lina"));
    let org = test.by(&jane).org("Acme");

    for path in ["", "/members", "/invitations"] {
        let answer = test.by(&lina).get(&format!("/v1/orgs/{org}{path}"));
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{path}");
    }
    let removal = test
        .by(&lina)
        .delete(&format!("/v1/orgs/{org}/members/{}", jane.id));
    assert_eq!(removal.status, StatusCode::NOT_FOUND);
    assert_eq!(
        test.by(&lina).get("/v1/orgs/no-such-org").status,
        StatusCode::NOT_FOUND
    );
}

fn keeps_admins_actions_to_admins(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    test.by(&omar)
        .join(&test.by(&jane).invite(&org, &test.email("omar"), "member"));
    let as_omar = test.by(&omar);

    let refused = [
        as_omar.post(
            &format!("/v1/orgs/{org}/invitations"),
            json!({ "email": test.email("lina"), "role": "member" }),
        ),
        as_omar.get(&format!("/v1/orgs/{org}/invitations")),
        as_omar.delete(&format!("/v1/orgs/{org}/invitations/any")),
        as_omar.put(
            &format!("/v1/orgs/{org}/members/{}", omar.id),
            json!({ "role": "admin" }),
        ),
        as_omar.delete(&format!("/v1/orgs/{org}/members/{}", jane.id)),
    ];

    for answer in refused {
        assert_eq!(
            (answer.status, answer.body["error"].clone()),
            (
                StatusCode::FORBIDDEN,
                json!("Only an org's admins can do this.")
            )
        );
    }
    assert_eq!(as_omar.roles(&org).len(), 2, "members may see the members");
}

fn lists_members_by_their_names(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    test.by(&omar)
        .join(&test.by(&jane).invite(&org, &test.email("omar"), "member"));
    let renamed = test.by(&omar).put("/v1/me", json!({ "name": "Omar K." }));
    assert_eq!(renamed.status, StatusCode::OK, "{renamed:?}");

    let listed = test.by(&jane).get(&format!("/v1/orgs/{org}/members"));

    // Jane kept the name her email gave her: jane-n@… → "jane-n".
    let names: Vec<&Value> = listed.body["members"]
        .as_array()
        .expect("a list of members")
        .iter()
        .map(|member| &member["name"])
        .collect();
    assert_eq!(
        names,
        [&json!(format!("jane-{}", test.n)), &json!("Omar K.")]
    );
}

// --- Pictures -------------------------------------------------------------------------------

/// A PNG as far as its first bytes tell: its signature, then filler.
fn png() -> Vec<u8> {
    [
        &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..],
        &[7; 64],
    ]
    .concat()
}

/// Jane's org with Omar in it, as a member: the org's id.
fn acme_with_omar(test: &Test, jane: &Person, omar: &Person) -> String {
    let org = test.by(jane).org("Acme");
    test.by(omar)
        .join(&test.by(jane).invite(&org, &test.email("omar"), "member"));
    org
}

fn shows_a_members_picture_to_the_org_until_it_is_taken_off(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = acme_with_omar(test, &jane, &omar);
    let address = format!("/v1/orgs/{org}/members/{}/picture", omar.id);

    // Sent as anything: its type is read from its bytes.
    let set = test.by(&omar).send_bytes(
        Method::PUT,
        "/v1/me/picture",
        "application/octet-stream",
        png(),
    );

    assert_eq!(set.status, StatusCode::OK, "{set:?}");
    let at = set.body["pictureAt"].as_i64().expect("when it was set");
    let listed = test.by(&jane).get(&format!("/v1/orgs/{org}/members"));
    let shown = listed.body["members"]
        .as_array()
        .expect("a list of members")
        .iter()
        .find(|member| member["userId"] == json!(omar.id))
        .map(|member| member["pictureAt"].clone());
    assert_eq!(shown, Some(json!(at)));
    let picture = test.by(&jane).download(&format!("{address}?v={at}"), None);
    assert_eq!(picture.status, StatusCode::OK);
    assert_eq!(picture.header("Content-Type"), Some("image/png"));
    assert_eq!(
        picture.header("Cache-Control"),
        Some("private, max-age=31536000, immutable")
    );
    assert_eq!(picture.body, png());

    let removed = test.by(&omar).delete("/v1/me/picture");

    assert_eq!(removed.status, StatusCode::OK, "{removed:?}");
    assert_eq!(removed.body["pictureAt"], Value::Null);
    assert_eq!(
        test.by(&jane).download(&address, None).status,
        StatusCode::NOT_FOUND
    );
}

fn refuses_what_is_not_a_picture_or_over_2_mb(test: &Test) {
    let jane = test.person("jane");
    let set = |bytes: Vec<u8>| {
        test.by(&jane)
            .send_bytes(Method::PUT, "/v1/me/picture", "image/png", bytes)
    };

    let pdf = set(b"%PDF-1.7 and the rest".to_vec());
    let large = set([png(), vec![0; 2 * 1024 * 1024]].concat());

    assert_eq!(pdf.status, StatusCode::BAD_REQUEST, "{pdf:?}");
    assert_eq!(pdf.error(), "A picture is a PNG, JPEG, GIF or WebP image.");
    assert_eq!(large.status, StatusCode::PAYLOAD_TOO_LARGE, "{large:?}");
    assert_eq!(
        test.by(&jane).get("/v1/me").body["pictureAt"],
        Value::Null,
        "none set"
    );
}

fn hides_a_picture_outside_its_members_orgs(test: &Test) {
    let (jane, omar, lina) = (
        test.person("jane"),
        test.person("omar"),
        test.person("lina"),
    );
    let org = acme_with_omar(test, &jane, &omar);
    test.by(&omar)
        .send_bytes(Method::PUT, "/v1/me/picture", "image/png", png());
    let lina_org = test.by(&lina).org("Globex");

    // Lina is in no org of Omar's: neither through Acme, nor through her own.
    let outside = test
        .by(&lina)
        .download(&format!("/v1/orgs/{org}/members/{}/picture", omar.id), None);
    let not_a_member = test.by(&lina).download(
        &format!("/v1/orgs/{lina_org}/members/{}/picture", omar.id),
        None,
    );
    // Jane has set none.
    let none_set = test
        .by(&omar)
        .download(&format!("/v1/orgs/{org}/members/{}/picture", jane.id), None);

    assert_eq!(outside.status, StatusCode::NOT_FOUND);
    assert_eq!(not_a_member.status, StatusCode::NOT_FOUND);
    assert_eq!(none_set.status, StatusCode::NOT_FOUND);
}

// --- Roles and leaving ----------------------------------------------------------------------

fn changes_roles_but_always_keeps_an_admin(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    test.by(&omar)
        .join(&test.by(&jane).invite(&org, &test.email("omar"), "member"));
    let role = |of: &Person, role: &str| {
        test.by(&jane)
            .put(
                &format!("/v1/orgs/{org}/members/{}", of.id),
                json!({ "role": role }),
            )
            .status
    };

    assert_eq!(
        role(&jane, "member"),
        StatusCode::CONFLICT,
        "the last admin"
    );
    assert_eq!(role(&omar, "admin"), StatusCode::NO_CONTENT);
    assert_eq!(
        role(&jane, "member"),
        StatusCode::NO_CONTENT,
        "omar is an admin now"
    );
    let roles = test.by(&omar).roles(&org);
    assert!(roles.contains(&(jane.id.clone(), "member".to_string())));
    assert!(roles.contains(&(omar.id.clone(), "admin".to_string())));
    let unknown = test.by(&omar).put(
        &format!("/v1/orgs/{org}/members/nobody"),
        json!({ "role": "admin" }),
    );
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
}

fn never_loses_its_last_admin_however_close_together(test: &Test) {
    let (jane, omar) = (test.person("jane"), test.person("omar"));
    let org = test.by(&jane).org("Acme");
    test.by(&omar)
        .join(&test.by(&jane).invite(&org, &test.email("omar"), "admin"));

    // Each demotes the other at the same moment.
    let threads: Vec<_> = [(&jane, &omar), (&omar, &jane)]
        .map(|(by, other)| {
            let (api, ip, token) = (Arc::clone(&test.api), test.ip(), by.token.clone());
            let path = format!("/v1/orgs/{org}/members/{}", other.id);
            std::thread::spawn(move || {
                api.call(
                    Method::PUT,
                    &path,
                    &ip,
                    Some(&token),
                    Some(json!({ "role": "member" })),
                )
                .status
            })
        })
        .into_iter()
        .collect();
    for thread in threads {
        thread.join().expect("the call ran");
    }

    let roles = test.by(&jane).roles(&org);
    let admins = roles.iter().filter(|(_, role)| role == "admin").count();
    assert_eq!(admins, 1, "{roles:?}");
}

fn removes_members_and_lets_them_leave(test: &Test) {
    let (jane, omar, lina) = (
        test.person("jane"),
        test.person("omar"),
        test.person("lina"),
    );
    let org = test.by(&jane).org("Acme");
    test.by(&omar)
        .join(&test.by(&jane).invite(&org, &test.email("omar"), "member"));
    test.by(&lina)
        .join(&test.by(&jane).invite(&org, &test.email("lina"), "member"));

    let removed = test
        .by(&jane)
        .delete(&format!("/v1/orgs/{org}/members/{}", omar.id));
    let left = test
        .by(&lina)
        .delete(&format!("/v1/orgs/{org}/members/{}", lina.id));
    let last = test
        .by(&jane)
        .delete(&format!("/v1/orgs/{org}/members/{}", jane.id));

    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    assert_eq!(left.status, StatusCode::NO_CONTENT);
    assert_eq!(
        last.status,
        StatusCode::CONFLICT,
        "the last admin can't leave"
    );
    assert_eq!(test.by(&omar).get("/v1/orgs").body["orgs"], json!([]));
    assert_eq!(
        test.by(&omar).get(&format!("/v1/orgs/{org}")).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&jane).roles(&org),
        [(jane.id.clone(), "admin".to_string())]
    );
}

fn main() {
    support::people::run(
        1,
        &tests![
            creates_an_org_its_creator_administers,
            refuses_a_blank_or_long_org_name,
            needs_a_session_for_every_org_action,
            joins_an_org_with_its_code_shown_once,
            creates_an_account_in_the_org_with_its_code,
            uses_an_orgs_code_once,
            joins_only_with_a_code_made_out_to_ones_own_email,
            lets_one_join_count_however_close_together_a_code_is_used,
            refuses_inviting_a_member_or_what_is_not_an_email,
            refuses_an_account_code_to_join_with,
            refuses_an_unknown_code,
            holds_back_an_ip_guessing_codes,
            lists_and_revokes_open_invitations,
            refuses_a_role_that_does_not_exist,
            hides_an_org_from_those_outside_it,
            keeps_admins_actions_to_admins,
            lists_members_by_their_names,
            shows_a_members_picture_to_the_org_until_it_is_taken_off,
            refuses_what_is_not_a_picture_or_over_2_mb,
            hides_a_picture_outside_its_members_orgs,
            changes_roles_but_always_keeps_an_admin,
            never_loses_its_last_admin_however_close_together,
            removes_members_and_lets_them_leave,
        ],
    );
}
