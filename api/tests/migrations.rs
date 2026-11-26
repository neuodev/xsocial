//! The schema (migrations/), applied in order to an empty in-memory SQLite, the engine D1 runs,
//! with foreign keys enforced as D1 always does: what each table stores, and what its CHECKs,
//! keys and references refuse. The routes that write these rows are tested on their own
//! (tests/accounts.rs).

use std::fs;
use std::path::Path;

use rusqlite::types::Value;
use rusqlite::{Connection, params};

/// A fresh database with every migration applied, in the order of their file names
/// (0001_accounts.sql, 0002_…), as `wrangler d1 migrations apply` does.
fn database() -> Connection {
    let db = empty();
    migrate(&db, |_| true);
    db
}

/// An empty database, with foreign keys on.
fn empty() -> Connection {
    let db = Connection::open_in_memory().expect("an in-memory database opens");
    db.pragma_update(None, "foreign_keys", true)
        .expect("foreign keys turn on");
    db
}

/// Applies to `db`, in order, the migrations whose file name `pick` takes.
fn migrate(db: &Connection, pick: impl Fn(&str) -> bool) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let mut files: Vec<_> = fs::read_dir(&folder)
        .expect("migrations/ is readable")
        .map(|entry| entry.expect("a migration is readable").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "sql"))
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(&pick)
        })
        .collect();
    files.sort();

    // Each file in a transaction of its own, as D1 applies them: all of it lands, or none does.
    for file in files {
        let sql = fs::read_to_string(&file).expect("a migration is text");
        let transaction = db
            .unchecked_transaction()
            .expect("a migration's transaction begins");
        transaction
            .execute_batch(&sql)
            .and_then(|()| transaction.commit())
            .unwrap_or_else(|error| panic!("{} fails: {error}", file.display()));
    }
}

/// A well-formed Argon2id hash, as the API stores one (the salt and hash are made up).
const PASSWORD: &str = "$argon2id$v=19$m=4096,t=1,p=1$c2FsdHNhbHQ$aGFzaGhhc2hoYXNo";

/// A SHA-256 as stored: 64 lower-case hex digits. `digest('a')` is "aaaa…a".
fn digest(digit: char) -> String {
    digit.to_string().repeat(64)
}

fn add_user(db: &Connection, id: &str, email: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO users (id, email, password, created_at, updated_at) VALUES (?1, ?2, ?3, 1, 1)",
        params![id, email, PASSWORD],
    )
}

fn add_org(db: &Connection, id: &str, name: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO orgs (id, name, created_at, updated_at) VALUES (?1, ?2, 1, 1)",
        params![id, name],
    )
}

fn add_member(db: &Connection, org: &str, user: &str, role: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO members (org_id, user_id, role, created_at, updated_at)
         VALUES (?1, ?2, ?3, 1, 1)",
        params![org, user, role],
    )
}

fn add_session(db: &Connection, id: &str, user: &str, token_hash: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO sessions (id, user_id, token_hash, device, created_at, used_at, expires_at)
         VALUES (?1, ?2, ?3, 'Jane''s MacBook Pro', 1, 1, 2)",
        params![id, user, token_hash],
    )
}

fn count(db: &Connection, table: &str) -> i64 {
    db.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
        row.get(0)
    })
    .expect("the table counts")
}

/// A database with one user, `jane`, admin of one org, `acme`.
fn with_jane_at_acme() -> Connection {
    let db = database();
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_org(&db, "acme", "Acme").unwrap();
    add_member(&db, "acme", "jane", "admin").unwrap();
    db
}

#[test]
fn applies_every_migration_to_an_empty_database() {
    let db = database();

    for table in [
        "users",
        "sessions",
        "orgs",
        "members",
        "invitations",
        "throttles",
        "conversations",
        "conversation_members",
        "conversation_messages",
        "conversation_reactions",
        "conversation_files",
        "conversation_mentions",
        "thread_followers",
        "leads",
        "blacklist",
        "tags",
        "notes",
        "runs",
        "scrapes",
        "activities",
        "activity_tags",
        "proposals",
        "choices",
        "engagements",
        "responses",
        "profile_views",
        "refs",
        "org_settings",
        "org_secrets",
        "member_settings",
        "usage",
        "researches",
        "schedules",
        "paces",
        "imports",
        "import_tables",
        "import_ids",
        "chats",
        "messages",
        "message_images",
        "message_files",
        "links",
        "knowledge_files",
        "content_tags",
        "idea_groups",
        "ideas",
        "idea_tags",
        "idea_refs",
        "ref_tags",
        "assets",
        "asset_tags",
        "publication_sources",
        "publication_refs",
        "publication_tags",
        "publication_assets",
        "mock_publications",
        "strategies",
        "strategy_drafts",
        "publora_webhooks",
        "channel_owners",
        "skills",
        "repositories",
        "issue_numbers",
        "issue_labels",
        "issues",
        "issue_label_links",
        "issue_comments",
        "projects",
        "issue_ideas",
        "idea_comments",
        "issue_pulls",
        "repository_layers",
        "diffs",
        "pull_views",
        "annotations",
        "annotation_replies",
        "companies",
        "employees",
        "lead_tags",
        "company_tags",
        "lead_tag_links",
        "company_tag_links",
        "company_lookups",
        "publora_keys",
        "publora_accounts",
        "key_accounts",
        "visits",
    ] {
        assert_eq!(count(&db, table), 0, "{table}");
    }
}

// --- users ---------------------------------------------------------------------------------

#[test]
fn stores_an_email_only_trimmed_and_lower_cased() {
    let db = database();

    assert!(add_user(&db, "a", "jane@example.com").is_ok());
    assert!(add_user(&db, "b", "Jane@example.com").is_err());
    assert!(add_user(&db, "c", " jane2@example.com").is_err());
}

#[test]
fn refuses_what_is_not_an_email() {
    let db = database();

    for email in [
        "",
        "jane",
        "@example.com",
        "jane@",
        &format!("{}@x.co", "a".repeat(250)),
    ] {
        assert!(add_user(&db, email, email).is_err(), "{email:?}");
    }
}

#[test]
fn gives_an_email_one_account() {
    let db = database();
    add_user(&db, "a", "jane@example.com").unwrap();

    assert!(add_user(&db, "b", "jane@example.com").is_err());
}

#[test]
fn stores_only_an_argon2id_hash_as_the_password() {
    let db = database();
    let add = |password: &str| {
        db.execute(
            "INSERT INTO users (id, email, password, created_at, updated_at)
             VALUES ('a', 'jane@example.com', ?1, 1, 1)",
            [password],
        )
    };

    assert!(add("hunter2hunter2").is_err());
    assert!(add("$argon2i$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA").is_err());
    assert!(add(PASSWORD).is_ok());
}

#[test]
fn names_a_user_trimmed_in_1_to_100_characters() {
    let db = with_jane_at_acme();
    let rename = |name: &str| db.execute("UPDATE users SET name = ?1 WHERE id = 'jane'", [name]);

    assert!(rename("").is_err());
    assert!(rename(" Jane").is_err());
    assert!(rename(&"j".repeat(101)).is_err());
    assert!(rename("Jane Doe").is_ok());
}

#[test]
fn has_a_user_with_no_picture_or_one_set_at_a_time() {
    let db = with_jane_at_acme();
    let set =
        |at: Option<i64>| db.execute("UPDATE users SET picture_at = ?1 WHERE id = 'jane'", [at]);

    assert!(set(Some(0)).is_err());
    assert!(set(Some(1_767_225_600_000)).is_ok());
    assert!(set(None).is_ok(), "none set yet");
}

#[test]
fn names_the_users_from_before_0050_by_their_emails_local_part() {
    let db = empty();
    migrate(&db, |name| name < "0050");
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_user(&db, "omar", "omar.k@acme.io").unwrap();
    add_user(&db, "odd", "@odd@example.com").unwrap();
    add_user(&db, "long", &format!("{}@x.co", "l".repeat(120))).unwrap();

    migrate(&db, |name| name >= "0050");

    let names: Vec<(String, String)> = db
        .prepare("SELECT id, name FROM users ORDER BY id")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        names,
        [
            ("jane".into(), "jane".into()),
            ("long".into(), "l".repeat(100)),
            ("odd".into(), "@odd@example.com".into()),
            ("omar".into(), "omar.k".into()),
        ]
    );
}

// --- sessions ------------------------------------------------------------------------------

#[test]
fn stores_a_sessions_token_only_as_its_sha256() {
    let db = with_jane_at_acme();

    assert!(add_session(&db, "a", "jane", "not-a-digest").is_err());
    assert!(add_session(&db, "b", "jane", &digest('A')).is_err());
    assert!(add_session(&db, "c", "jane", &"a".repeat(63)).is_err());
    assert!(add_session(&db, "d", "jane", &digest('a')).is_ok());
    assert!(
        add_session(&db, "e", "jane", &digest('a')).is_err(),
        "one session per token"
    );
}

#[test]
fn keeps_a_sessions_times_in_order() {
    let db = with_jane_at_acme();
    let add = |created: i64, used: i64, expires: i64| {
        db.execute(
            "INSERT INTO sessions (id, user_id, token_hash, device, created_at, used_at, expires_at)
             VALUES ('a', 'jane', ?1, 'Mac', ?2, ?3, ?4)",
            params![digest('a'), created, used, expires],
        )
    };

    assert!(add(2, 1, 3).is_err(), "used before it was created");
    assert!(add(1, 3, 3).is_err(), "used once it had expired");
    assert!(add(1, 2, 3).is_ok());
}

#[test]
fn ends_a_users_sessions_and_memberships_with_their_account() {
    let db = with_jane_at_acme();
    add_session(&db, "a", "jane", &digest('a')).unwrap();

    db.execute("DELETE FROM users WHERE id = 'jane'", [])
        .unwrap();

    assert_eq!(count(&db, "sessions"), 0);
    assert_eq!(count(&db, "members"), 0);
    assert_eq!(count(&db, "orgs"), 1, "the org stays");
}

// --- orgs and members ----------------------------------------------------------------------

#[test]
fn names_an_org_with_no_padding() {
    let db = database();

    assert!(add_org(&db, "a", "").is_err());
    assert!(add_org(&db, "b", " Acme").is_err());
    assert!(add_org(&db, "c", &"a".repeat(101)).is_err());
    assert!(add_org(&db, "d", "Acme").is_ok());
}

#[test]
fn makes_a_member_an_admin_or_a_member() {
    let db = with_jane_at_acme();
    add_user(&db, "omar", "omar@example.com").unwrap();

    assert!(add_member(&db, "acme", "omar", "owner").is_err());
    assert!(add_member(&db, "acme", "omar", "member").is_ok());
}

#[test]
fn makes_a_user_a_member_of_an_org_once() {
    let db = with_jane_at_acme();

    assert!(add_member(&db, "acme", "jane", "member").is_err());
}

#[test]
fn makes_only_existing_users_members_of_existing_orgs() {
    let db = with_jane_at_acme();

    assert!(add_member(&db, "acme", "nobody", "member").is_err());
    assert!(add_member(&db, "nowhere", "jane", "member").is_err());
}

#[test]
fn removes_an_orgs_members_with_it() {
    let db = with_jane_at_acme();

    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();

    assert_eq!(count(&db, "members"), 0);
    assert_eq!(count(&db, "users"), 1, "jane keeps her account");
}

// --- invitations ---------------------------------------------------------------------------

/// Adds an invitation for omar, its code's hash made of `digit`, open for a week from 1.
fn invite(
    db: &Connection,
    digit: char,
    org: Option<&str>,
    role: Option<&str>,
    created_by: Option<&str>,
) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO invitations (id, code_hash, email, org_id, role, created_by, created_at,
                                  expires_at)
         VALUES (?1, ?2, 'omar@example.com', ?3, ?4, ?5, 1, 604800001)",
        params![digit.to_string(), digest(digit), org, role, created_by],
    )
}

#[test]
fn makes_an_orgs_invitation_with_a_role_by_an_admin() {
    let db = with_jane_at_acme();

    assert!(invite(&db, 'a', Some("acme"), Some("member"), Some("jane")).is_ok());
    assert!(
        invite(&db, 'b', Some("acme"), None, Some("jane")).is_err(),
        "no role"
    );
    assert!(
        invite(&db, 'c', Some("acme"), Some("member"), None).is_err(),
        "nobody made it"
    );
    assert!(invite(&db, 'd', Some("acme"), Some("guest"), Some("jane")).is_err());
}

#[test]
fn makes_an_account_invitation_with_no_org_role_or_maker() {
    let db = with_jane_at_acme();

    assert!(invite(&db, 'a', None, None, None).is_ok());
    assert!(invite(&db, 'b', None, Some("member"), None).is_err());
    assert!(invite(&db, 'c', None, None, Some("jane")).is_err());
}

#[test]
fn keeps_the_accepted_invitations_through_0012_with_who_accepted_them() {
    let db = empty();
    migrate(&db, |name| name < "0012");
    add_user(&db, "jane", "jane@example.com").unwrap();
    db.execute_batch(&format!(
        "INSERT INTO invitations (id, code_hash, created_at, expires_at, accepted_by, accepted_at)
         VALUES ('used', '{}', 1, 2, 'jane', 1);
         INSERT INTO invitations (id, code_hash, created_at, expires_at)
         VALUES ('open', '{}', 1, 2);
         INSERT INTO throttles (key, failures, failed_at) VALUES ('ip:203.0.113.7', 3, 1);",
        digest('a'),
        digest('b')
    ))
    .unwrap();

    migrate(&db, |name| name >= "0012");

    let kept: Vec<(String, String)> = db
        .prepare("SELECT id, email FROM invitations")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(kept, [("used".into(), "jane@example.com".into())]);
    assert_eq!(count(&db, "throttles"), 1);
}

#[test]
fn lets_a_code_come_round_again() {
    let db = with_jane_at_acme();
    invite(&db, 'a', None, None, None).unwrap();

    let again = db.execute(
        "INSERT INTO invitations (id, code_hash, email, created_at, expires_at)
         VALUES ('z', ?1, 'lina@example.com', 1, 2)",
        [digest('a')],
    );

    assert!(
        again.is_ok(),
        "the API keeps open codes apart, not the schema"
    );
}

#[test]
fn makes_an_invitation_out_to_one_trimmed_lower_cased_email() {
    let db = with_jane_at_acme();
    let invite = |id: &str, email: Option<&str>| {
        db.execute(
            "INSERT INTO invitations (id, code_hash, email, created_at, expires_at)
             VALUES (?1, ?2, ?3, 1, 2)",
            params![id, digest('b'), email],
        )
    };

    assert!(invite("1", Some("omar@example.com")).is_ok());
    assert!(invite("2", None).is_err());
    assert!(invite("3", Some("Omar@example.com")).is_err());
    assert!(invite("4", Some(" omar@example.com")).is_err());
    assert!(invite("5", Some("omar")).is_err());
}

#[test]
fn records_who_accepted_an_invitation_and_when_together() {
    let db = with_jane_at_acme();
    invite(&db, 'a', None, None, None).unwrap();
    let accept = |by: Option<&str>, at: Option<i64>| {
        db.execute(
            "UPDATE invitations SET accepted_by = ?1, accepted_at = ?2 WHERE id = 'a'",
            params![by, at],
        )
    };

    assert!(accept(Some("jane"), None).is_err());
    assert!(accept(None, Some(5)).is_err());
    assert!(accept(Some("jane"), Some(5)).is_ok());
}

#[test]
fn never_both_accepts_and_revokes_an_invitation() {
    let db = with_jane_at_acme();
    invite(&db, 'a', None, None, None).unwrap();
    db.execute(
        "UPDATE invitations SET accepted_by = 'jane', accepted_at = 5 WHERE id = 'a'",
        [],
    )
    .unwrap();

    let revoke = db.execute("UPDATE invitations SET revoked_at = 6 WHERE id = 'a'", []);

    assert!(revoke.is_err());
}

#[test]
fn removes_an_orgs_invitations_with_it() {
    let db = with_jane_at_acme();
    invite(&db, 'a', Some("acme"), Some("member"), Some("jane")).unwrap();
    invite(&db, 'b', None, None, None).unwrap();

    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();

    assert_eq!(count(&db, "invitations"), 1, "the account invitation stays");
}

// --- throttles -----------------------------------------------------------------------------

#[test]
fn throttles_an_email_address_an_ip_or_its_codes() {
    let db = database();
    let add = |key: &str| {
        db.execute(
            "INSERT INTO throttles (key, failures, failed_at) VALUES (?1, 1, 1)",
            [key],
        )
    };

    assert!(add("email:jane@example.com").is_ok());
    assert!(add("ip:203.0.113.7").is_ok());
    assert!(add("code:203.0.113.7").is_ok());
    assert!(add("email:").is_err());
    assert!(add("jane@example.com").is_err());
}

// --- leads ---------------------------------------------------------------------------------

const JANE_DOE: &str = "https://www.linkedin.com/in/jane-doe";

fn add_lead(db: &Connection, id: &str, org: &str, url: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO leads (id, org_id, owner_id, linkedin_url, created_at, updated_at)
         VALUES (?1, ?2, 'jane', ?3, 1, 1)",
        params![id, org, url],
    )
}

#[test]
fn keeps_a_profile_once_per_org() {
    let db = with_jane_at_acme();
    add_org(&db, "globex", "Globex").unwrap();

    assert!(add_lead(&db, "a", "acme", JANE_DOE).is_ok());
    assert!(add_lead(&db, "b", "acme", JANE_DOE).is_err());
    assert!(
        add_lead(&db, "c", "globex", JANE_DOE).is_ok(),
        "another org's"
    );
}

#[test]
fn stores_only_a_canonical_profile_link() {
    let db = with_jane_at_acme();

    for url in [
        "https://www.linkedin.com/in/",
        "linkedin.com/in/jane-doe",
        "https://www.linkedin.com/company/acme",
    ] {
        assert!(add_lead(&db, url, "acme", url).is_err(), "{url}");
    }
}

#[test]
fn refuses_blank_details_and_an_unknown_owner() {
    let db = with_jane_at_acme();
    add_lead(&db, "a", "acme", JANE_DOE).unwrap();
    let set = |column: &str| {
        db.execute(
            &format!("UPDATE leads SET {column} = '' WHERE id = 'a'"),
            [],
        )
    };

    for column in ["name", "picture_url", "headline", "location"] {
        assert!(set(column).is_err(), "{column}");
    }
    assert!(
        db.execute("UPDATE leads SET owner_id = 'nobody' WHERE id = 'a'", [])
            .is_err()
    );
}

#[test]
fn removes_an_orgs_leads_and_their_notes_with_it() {
    let db = with_jane_at_acme();
    add_lead(&db, "a", "acme", JANE_DOE).unwrap();
    add_note(&db, "n", "acme", "a", "Met at a meetup.").unwrap();

    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();

    assert_eq!(count(&db, "leads"), 0);
    assert_eq!(count(&db, "notes"), 0);
}

// --- blacklist -----------------------------------------------------------------------------

#[test]
fn blacklists_a_profile_once_per_org() {
    let db = with_jane_at_acme();
    let blacklist = |id: &str, url: &str| {
        db.execute(
            "INSERT INTO blacklist (id, org_id, linkedin_url, created_by, created_at)
             VALUES (?1, 'acme', ?2, 'jane', 1)",
            params![id, url],
        )
    };

    assert!(blacklist("a", JANE_DOE).is_ok());
    assert!(blacklist("b", JANE_DOE).is_err());
    assert!(blacklist("c", "jane-doe").is_err());
}

// --- tags ----------------------------------------------------------------------------------

fn add_tag(
    db: &Connection,
    id: &str,
    name: &str,
    priority: Option<i64>,
) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO tags (id, org_id, name, description, priority, created_at, updated_at)
         VALUES (?1, 'acme', ?2, 'A job they share.', ?3, 1, 1)",
        params![id, name, priority],
    )
}

#[test]
fn names_a_tag_once_per_org_whatever_its_case() {
    let db = with_jane_at_acme();

    assert!(add_tag(&db, "a", "Job post", None).is_ok());
    assert!(add_tag(&db, "b", "JOB POST", None).is_err());
}

#[test]
fn takes_a_trimmed_name_of_1_to_40_characters() {
    let db = with_jane_at_acme();

    assert!(
        add_tag(&db, "a", &"ع".repeat(40), None).is_ok(),
        "characters, not bytes"
    );
    for name in ["", " Job post", &"x".repeat(41)] {
        assert!(add_tag(&db, name, name, None).is_err(), "{name:?}");
    }
}

#[test]
fn ranks_no_two_tags_at_one_place() {
    let db = with_jane_at_acme();

    assert!(add_tag(&db, "a", "Job post", Some(0)).is_ok());
    assert!(add_tag(&db, "b", "Funding", Some(0)).is_err());
    assert!(add_tag(&db, "c", "Launch", Some(1)).is_ok());
    assert!(add_tag(&db, "d", "Event", None).is_ok());
    assert!(
        add_tag(&db, "e", "Hiring", None).is_ok(),
        "any number unranked"
    );
    assert!(add_tag(&db, "f", "Award", Some(-1)).is_err());
}

// --- notes ---------------------------------------------------------------------------------

fn add_note(
    db: &Connection,
    id: &str,
    org: &str,
    lead: &str,
    text: &str,
) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO notes (id, org_id, lead_id, member_id, text, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'jane', ?4, 1, 1)",
        params![id, org, lead, text],
    )
}

#[test]
fn writes_a_note_only_on_a_lead_of_its_own_org() {
    let db = with_jane_at_acme();
    add_org(&db, "globex", "Globex").unwrap();
    add_lead(&db, "a", "acme", JANE_DOE).unwrap();

    assert!(add_note(&db, "n", "acme", "a", "Met at a meetup.").is_ok());
    assert!(add_note(&db, "m", "globex", "a", "Met at a meetup.").is_err());
    assert!(add_note(&db, "o", "acme", "nobody", "Met at a meetup.").is_err());
}

#[test]
fn refuses_a_blank_or_untrimmed_note() {
    let db = with_jane_at_acme();
    add_lead(&db, "a", "acme", JANE_DOE).unwrap();

    for text in ["", " ", " Met at a meetup."] {
        assert!(add_note(&db, text, "acme", "a", text).is_err(), "{text:?}");
    }
}

// --- runs ----------------------------------------------------------------------------------

fn add_run(db: &Connection, id: &str, org: &str, slot: Option<&str>) -> rusqlite::Result<usize> {
    let trigger = if slot.is_some() {
        "scheduled"
    } else {
        "manual"
    };
    db.execute(
        "INSERT INTO runs (id, org_id, started_by, trigger, slot, status, started_at, lease_until)
         VALUES (?1, ?2, 'jane', ?3, ?4, 'running', 1, 2)",
        params![id, org, trigger, slot],
    )
}

fn finish_run(db: &Connection, id: &str) {
    db.execute(
        "UPDATE runs SET status = 'succeeded', finished_at = 3 WHERE id = ?1",
        [id],
    )
    .unwrap();
}

#[test]
fn runs_one_run_of_an_org_at_a_time() {
    let db = with_jane_at_acme();
    add_org(&db, "globex", "Globex").unwrap();

    assert!(add_run(&db, "a", "acme", None).is_ok());
    assert!(add_run(&db, "b", "acme", None).is_err());
    assert!(add_run(&db, "c", "globex", None).is_ok(), "another org's");
    finish_run(&db, "a");
    assert!(add_run(&db, "d", "acme", Some("2026-10-22T08:00")).is_ok());
}

#[test]
fn hears_from_a_run_only_once_it_started() {
    let db = with_jane_at_acme();
    add_run(&db, "a", "acme", None).unwrap();
    let heard = |at: i64| db.execute("UPDATE runs SET heard_at = ?1 WHERE id = 'a'", [at]);

    assert!(heard(1).is_ok(), "as it starts");
    assert!(heard(5).is_ok());
    assert!(heard(0).is_err(), "before it started");
}

#[test]
fn names_a_slot_for_a_scheduled_run_only() {
    let db = with_jane_at_acme();
    let add = |id: &str, trigger: &str, slot: Option<&str>| {
        db.execute(
            "INSERT INTO runs (id, org_id, started_by, trigger, slot, status, started_at,
                               lease_until, finished_at)
             VALUES (?1, 'acme', 'jane', ?2, ?3, 'failed', 1, 2, 3)",
            params![id, trigger, slot],
        )
    };

    assert!(add("a", "scheduled", Some("2026-10-22T08:00")).is_ok());
    assert!(add("b", "scheduled", None).is_err());
    assert!(add("c", "manual", Some("2026-10-22T08:00")).is_err());
    assert!(add("d", "scheduled", Some("8am")).is_err());
}

// --- scrapes -------------------------------------------------------------------------------

fn add_scrape(
    db: &Connection,
    id: &str,
    org: &str,
    run: &str,
    lead: &str,
) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO scrapes (id, org_id, run_id, lead_id, source, status, tier, started_at)
         VALUES (?1, ?2, ?3, ?4, 'posts', 'running', 'fresh', 1)",
        params![id, org, run, lead],
    )
}

/// Acme with Jane Doe as a lead (`lead`), a run (`run`), and its scrape of her posts (`scrape`).
fn with_a_scrape() -> Connection {
    let db = with_jane_at_acme();
    add_lead(&db, "lead", "acme", JANE_DOE).unwrap();
    add_run(&db, "run", "acme", None).unwrap();
    add_scrape(&db, "scrape", "acme", "run", "lead").unwrap();
    db
}

#[test]
fn scrapes_a_lead_once_per_run_and_source() {
    let db = with_a_scrape();

    assert!(add_scrape(&db, "again", "acme", "run", "lead").is_err());
}

#[test]
fn scrapes_only_a_lead_and_a_run_of_its_own_org() {
    let db = with_a_scrape();
    add_org(&db, "globex", "Globex").unwrap();
    add_run(&db, "theirs", "globex", None).unwrap();

    assert!(add_scrape(&db, "x", "globex", "theirs", "lead").is_err());
    assert!(add_scrape(&db, "y", "acme", "theirs", "lead").is_err());
}

#[test]
fn keeps_what_a_scrape_reports_in_step_with_its_status() {
    let db = with_a_scrape();
    let set = |assignments: &str| {
        db.execute(
            &format!("UPDATE scrapes SET {assignments} WHERE id = 'scrape'"),
            [],
        )
    };

    assert!(
        set("status = 'succeeded', finished_at = 2").is_err(),
        "no counts"
    );
    assert!(
        set("status = 'succeeded', finished_at = 2, found = 1, added = 2").is_err(),
        "more added than found"
    );
    assert!(
        set("status = 'failed', finished_at = 2").is_err(),
        "no error"
    );
    assert!(set("status = 'failed', finished_at = 2, error = 'Apify failed'").is_ok());
}

// --- activities ----------------------------------------------------------------------------

fn add_activity(
    db: &Connection,
    id: &str,
    kind: &str,
    external_id: &str,
    target: Option<&str>,
) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO activities (id, org_id, lead_id, scrape_id, kind, external_id, url,
                                 target_url, created_at)
         VALUES (?1, 'acme', 'lead', 'scrape', ?2, ?3, 'https://www.linkedin.com/feed/x', ?4, 1)",
        params![id, kind, external_id, target],
    )
}

#[test]
fn keeps_an_activity_once_per_lead_kind_and_linkedin_id() {
    let db = with_a_scrape();

    assert!(add_activity(&db, "a", "post", "123", None).is_ok());
    assert!(add_activity(&db, "b", "post", "123", None).is_err());
    assert!(
        add_activity(
            &db,
            "c",
            "comment",
            "123",
            Some("https://www.linkedin.com/feed/y")
        )
        .is_ok()
    );
}

#[test]
fn needs_the_post_a_comment_or_reaction_was_made_on() {
    let db = with_a_scrape();

    assert!(add_activity(&db, "a", "comment", "1", None).is_err());
    assert!(add_activity(&db, "b", "reaction", "2", None).is_err());
}

#[test]
fn counts_a_posts_engagement_all_at_once_or_not_at_all() {
    let db = with_a_scrape();
    add_activity(&db, "a", "post", "1", None).unwrap();
    let set = |assignments: &str| {
        db.execute(
            &format!("UPDATE activities SET {assignments} WHERE id = 'a'"),
            [],
        )
    };

    assert!(set("counted_at = 2, reaction_count = 3").is_err());
    assert!(
        set(
            "counted_at = 2, reaction_count = 3, comment_count = 1, share_count = 0,
             like_count = 3, celebrate_count = 0, support_count = 0, love_count = 0,
             insightful_count = 0, funny_count = 0"
        )
        .is_ok()
    );
}

#[test]
fn tags_an_activity_only_with_its_orgs_tags() {
    let db = with_a_scrape();
    add_activity(&db, "a", "post", "1", None).unwrap();
    add_tag(&db, "job", "Job post", None).unwrap();
    add_org(&db, "globex", "Globex").unwrap();
    db.execute(
        "INSERT INTO tags (id, org_id, name, description, created_at, updated_at)
         VALUES ('theirs', 'globex', 'Funding', 'A round.', 1, 1)",
        [],
    )
    .unwrap();
    let tag = |org: &str, tag: &str| {
        db.execute(
            "INSERT INTO activity_tags (org_id, activity_id, tag_id) VALUES (?1, 'a', ?2)",
            params![org, tag],
        )
    };

    assert!(tag("acme", "job").is_ok());
    assert!(tag("acme", "theirs").is_err());
    assert!(tag("globex", "theirs").is_err());
}

#[test]
fn removes_an_orgs_collection_with_it() {
    let db = with_a_scrape();
    add_activity(&db, "a", "post", "1", None).unwrap();
    add_tag(&db, "job", "Job post", None).unwrap();
    db.execute(
        "INSERT INTO activity_tags (org_id, activity_id, tag_id) VALUES ('acme', 'a', 'job')",
        [],
    )
    .unwrap();

    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();

    for table in ["runs", "scrapes", "activities", "activity_tags"] {
        assert_eq!(count(&db, table), 0, "{table}");
    }
}

// --- proposals -----------------------------------------------------------------------------

fn add_proposal(db: &Connection, id: &str, org: &str, activity: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO proposals (id, org_id, activity_id, kind, status, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'comment', 'writing', 1, 1)",
        params![id, org, activity],
    )
}

/// A database with jane's post `a`, and a proposal `p` being written for it.
fn with_a_proposal() -> Connection {
    let db = with_a_scrape();
    add_activity(&db, "a", "post", "1", None).unwrap();
    add_proposal(&db, "p", "acme", "a").unwrap();
    db
}

#[test]
fn proposes_once_per_activity_of_its_own_org() {
    let db = with_a_proposal();
    add_org(&db, "globex", "Globex").unwrap();
    add_activity(&db, "b", "post", "2", None).unwrap();

    assert!(add_proposal(&db, "again", "acme", "a").is_err());
    assert!(add_proposal(&db, "theirs", "globex", "b").is_err());
    assert!(add_proposal(&db, "q", "acme", "b").is_ok());
}

fn add_choice(
    db: &Connection,
    id: &str,
    position: i64,
    text: &str,
    pick: bool,
) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO choices (id, org_id, proposal_id, position, text, reason, pick)
         VALUES (?1, 'acme', 'p', ?2, ?3, 'Asks.', ?4)",
        params![id, position, text, pick],
    )
}

#[test]
fn keeps_one_choice_per_position_and_one_pick() {
    let db = with_a_proposal();

    assert!(add_choice(&db, "a", 1, "Congrats!", true).is_ok());
    assert!(
        add_choice(&db, "b", 2, "Which roles?", true).is_err(),
        "two picks"
    );
    assert!(
        add_choice(&db, "c", 1, "Again", false).is_err(),
        "one per position"
    );
    assert!(add_choice(&db, "d", 2, "Which roles?", false).is_ok());
}

#[test]
fn keeps_every_proposal_choice_and_schedule_through_0065() {
    let db = empty();
    migrate(&db, |name| name < "0065");
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_org(&db, "acme", "Acme").unwrap();
    add_member(&db, "acme", "jane", "admin").unwrap();
    add_lead(&db, "lead", "acme", JANE_DOE).unwrap();
    add_run(&db, "run", "acme", None).unwrap();
    add_scrape(&db, "scrape", "acme", "run", "lead").unwrap();
    add_activity(&db, "a", "post", "1", None).unwrap();
    add_proposal(&db, "p", "acme", "a").unwrap();
    add_choice(&db, "c", 1, "Congrats!", true).unwrap();
    add_schedule(&db, "s", "reaction", "scheduled").unwrap();

    migrate(&db, |name| name >= "0065");

    assert_eq!(count(&db, "proposals"), 1);
    assert_eq!(count(&db, "choices"), 1, "none lost with the old table");
    let carried: String = db
        .query_row(
            "SELECT proposal_id FROM schedules WHERE id = 's'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(carried, "p", "the schedule's key finds it again");
    db.execute(
        "UPDATE proposals SET status = 'cancelled' WHERE id = 'p'",
        [],
    )
    .unwrap();
    // The keys hold on the tables made anew: its choices and schedules go with it.
    db.execute("DELETE FROM activities WHERE id = 'a'", [])
        .unwrap();
    for table in ["proposals", "choices", "schedules"] {
        assert_eq!(count(&db, table), 0, "{table}");
    }
}

#[test]
fn removes_an_activitys_proposal_and_choices_with_it() {
    let db = with_a_proposal();
    add_choice(&db, "a", 1, "Congrats!", true).unwrap();

    db.execute("DELETE FROM activities WHERE id = 'a'", [])
        .unwrap();

    for table in ["proposals", "choices"] {
        assert_eq!(count(&db, table), 0, "{table}");
    }
}

// --- review --------------------------------------------------------------------------------

#[test]
fn keeps_an_activitys_media_only_as_json() {
    let db = with_a_scrape();
    add_activity(&db, "a", "post", "1", None).unwrap();
    let set = |media: &str| db.execute("UPDATE activities SET media = ?1 WHERE id = 'a'", [media]);

    assert!(set("photos").is_err());
    assert!(set(r#"{ "images": [], "card": null }"#).is_ok());
}

// --- engagements ---------------------------------------------------------------------------

/// Records `part` (with its reaction or text) by `member` on jane's post `a`, as `id`.
fn add_engagement(
    db: &Connection,
    id: &str,
    member: &str,
    part: &str,
    detail: Option<&str>,
) -> rusqlite::Result<usize> {
    let (reaction, text) = match part {
        "reaction" => (detail, None),
        "comment" => (None, detail),
        _ => (None, None),
    };
    db.execute(
        "INSERT INTO engagements (id, org_id, member_id, activity_id, part, reaction, text, source,
                                  made_at, created_at)
         VALUES (?1, 'acme', ?2, 'a', ?3, ?4, ?5, 'manual', 1, 1)",
        params![id, member, part, reaction, text],
    )
}

/// A database with jane's post `a`, and omar at acme too.
fn with_a_post_to_engage() -> Connection {
    let db = with_a_scrape();
    add_activity(&db, "a", "post", "1", None).unwrap();
    add_user(&db, "omar", "omar@example.com").unwrap();
    add_member(&db, "acme", "omar", "member").unwrap();
    db
}

#[test]
fn keeps_one_standing_reaction_and_one_repost_per_member() {
    let db = with_a_post_to_engage();

    assert!(add_engagement(&db, "a", "jane", "reaction", Some("like")).is_ok());
    assert!(add_engagement(&db, "b", "jane", "reaction", Some("love")).is_err());
    assert!(add_engagement(&db, "c", "omar", "reaction", Some("love")).is_ok());
    db.execute("UPDATE engagements SET undone_at = 2 WHERE id = 'a'", [])
        .unwrap();
    assert!(add_engagement(&db, "d", "jane", "reaction", Some("love")).is_ok());

    assert!(add_engagement(&db, "e", "jane", "repost", None).is_ok());
    assert!(add_engagement(&db, "f", "jane", "repost", None).is_err());
    assert!(add_engagement(&db, "g", "omar", "repost", None).is_ok());
}

#[test]
fn keeps_every_engagement_and_response_through_0061() {
    let db = empty();
    migrate(&db, |name| name < "0061");
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_org(&db, "acme", "Acme").unwrap();
    add_member(&db, "acme", "jane", "admin").unwrap();
    add_lead(&db, "lead", "acme", JANE_DOE).unwrap();
    add_run(&db, "run", "acme", None).unwrap();
    add_scrape(&db, "scrape", "acme", "run", "lead").unwrap();
    add_activity(&db, "a", "post", "1", None).unwrap();
    add_proposal(&db, "p", "acme", "a").unwrap();
    add_engagement(&db, "comment", "jane", "comment", Some("Well said!")).unwrap();
    add_response(
        &db,
        "reply",
        "reply",
        "Omar K",
        Some("urn:li:comment:(activity:1,2)"),
    )
    .unwrap();
    add_response(&db, "liked", "reaction", "Sami R", None).unwrap();
    add_schedule(&db, "sent", "comment", "done").unwrap();
    db.execute(
        "UPDATE schedules SET engagement_id = 'comment' WHERE id = 'sent'",
        [],
    )
    .unwrap();

    migrate(&db, |name| name >= "0061");

    assert_eq!(count(&db, "engagements"), 1);
    assert_eq!(count(&db, "responses"), 2, "none lost with the old table");
    let sent_as: String = db
        .query_row(
            "SELECT engagement_id FROM schedules WHERE id = 'sent'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(sent_as, "comment", "the schedule's key finds it again");
    // The keys hold on the tables made anew: a response goes with its engagement.
    db.execute("DELETE FROM schedules", []).unwrap();
    db.execute("DELETE FROM activities WHERE id = 'a'", [])
        .unwrap();
    assert_eq!(count(&db, "responses"), 0);
}

fn add_response(
    db: &Connection,
    id: &str,
    part: &str,
    by: &str,
    urn: Option<&str>,
) -> rusqlite::Result<usize> {
    let text = urn.map(|_| "Thanks!");
    db.execute(
        "INSERT INTO responses (id, org_id, engagement_id, part, text, linkedin_urn, by_name,
                                made_at, created_at)
         VALUES (?1, 'acme', 'comment', ?2, ?3, ?4, ?5, 1, 1)",
        params![id, part, text, urn, by],
    )
}

#[test]
fn records_a_response_once_per_reply_and_per_person() {
    let db = with_a_post_to_engage();
    add_engagement(&db, "comment", "jane", "comment", Some("Well said!")).unwrap();

    assert!(add_response(&db, "a", "reaction", "Jane Doe", None).is_ok());
    assert!(add_response(&db, "b", "reaction", "Jane Doe", None).is_err());
    assert!(add_response(&db, "c", "reaction", "Omar K", None).is_ok());
    assert!(
        add_response(
            &db,
            "d",
            "reply",
            "Jane Doe",
            Some("urn:li:comment:(activity:1,2)")
        )
        .is_ok()
    );
    assert!(
        add_response(
            &db,
            "e",
            "reply",
            "Omar K",
            Some("urn:li:comment:(activity:1,2)")
        )
        .is_err()
    );
    db.execute("DELETE FROM activities WHERE id = 'a'", [])
        .unwrap();
    for table in ["engagements", "responses"] {
        assert_eq!(count(&db, table), 0, "{table}");
    }
}

// --- profile views and refs ----------------------------------------------------------------

#[test]
fn records_a_view_by_a_lead_of_its_own_org_with_a_precision() {
    let db = with_a_scrape();
    add_org(&db, "globex", "Globex").unwrap();
    let add = |org: &str, precision: i64| {
        db.execute(
            "INSERT INTO profile_views (id, org_id, member_id, lead_id, viewed_at, precision,
                                        created_at)
             VALUES (?1, ?2, 'jane', 'lead', 1, ?3, 1)",
            params![format!("{org}-{precision}"), org, precision],
        )
    };

    assert!(add("acme", 60_000).is_ok());
    assert!(add("acme", 0).is_err());
    assert!(add("globex", 60_000).is_err());
}

fn add_ref(db: &Connection, id: &str, urn: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO refs (id, org_id, saved_by, kind, urn, url, page_url, created_at, updated_at)
         VALUES (?1, 'acme', 'jane', 'linkedin-post', ?2,
                 'https://www.linkedin.com/feed/update/x', 'https://www.linkedin.com/feed/', 1, 1)",
        params![id, urn],
    )
}

#[test]
fn saves_a_posts_ref_once_per_org() {
    let db = with_jane_at_acme();

    for urn in [
        "urn:li:activity:7517177661505503232",
        "urn:li:ugcPost:7515394705287716864",
        "urn:li:share:1",
    ] {
        assert!(add_ref(&db, urn, urn).is_ok(), "{urn}");
    }
    for urn in [
        "urn:li:inAppPromotion:16342",
        "urn:li:activity:",
        "urn:li:activity:12a",
        "7517177661505503232",
    ] {
        assert!(add_ref(&db, urn, urn).is_err(), "{urn}");
    }
    assert!(add_ref(&db, "again", "urn:li:share:1").is_err());

    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();
    assert_eq!(count(&db, "refs"), 0);
}

// --- settings ------------------------------------------------------------------------------

#[test]
fn gives_new_leads_only_to_someone_who_has_an_account() {
    let db = with_jane_at_acme();
    let name = |owner: &str| {
        db.execute(
            "INSERT INTO org_settings (org_id, run_budget_cents, posts_per_lead, collect_comments,
                                       default_owner_id, mock_publora, updated_at)
             VALUES ('acme', 100, 2, 0, ?1, 0, 1)
             ON CONFLICT (org_id) DO UPDATE SET default_owner_id = ?1",
            [owner],
        )
    };

    assert!(name("jane").is_ok());
    assert!(name("nobody").is_err(), "no such user");
}

#[test]
fn keeps_every_orgs_settings_through_0064_with_2_posts_per_lead() {
    let db = empty();
    migrate(&db, |name| name < "0064");
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_org(&db, "acme", "Acme").unwrap();
    db.execute(
        "INSERT INTO org_settings (org_id, run_budget_cents, collect_comments, default_owner_id,
                                   updated_at)
         VALUES ('acme', 350, 1, 'jane', 1)",
        [],
    )
    .unwrap();

    migrate(&db, |name| name >= "0064");

    let kept: (i64, i64, i64, String) = db
        .query_row(
            "SELECT run_budget_cents, posts_per_lead, collect_comments, default_owner_id
             FROM org_settings",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(kept, (350, 2, 1, "jane".to_string()));
}

/// Keeps `name` as Acme's secret, set by Jane.
fn set_secret(db: &Connection, name: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO org_secrets (org_id, name, sealed, hint, updated_by, updated_at)
         VALUES ('acme', ?1, 'c2VhbGVk', '…1234', 'jane', 1)",
        [name],
    )
}

#[test]
fn keeps_one_of_each_secret_an_org() {
    let db = with_jane_at_acme();

    assert!(set_secret(&db, "apify-token").is_ok());
    assert!(set_secret(&db, "github-token").is_ok());
    assert!(set_secret(&db, "apify-token").is_err(), "one of each");
}

#[test]
fn keeps_the_secrets_through_0035_and_gone_with_their_org() {
    let db = empty();
    migrate(&db, |name| name < "0035");
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_org(&db, "acme", "Acme").unwrap();
    set_secret(&db, "apify-token").unwrap();
    set_secret(&db, "publora-key").unwrap();

    migrate(&db, |name| name >= "0035");

    assert_eq!(count(&db, "org_secrets"), 1, "the Apify token");
    assert_eq!(count(&db, "publora_keys"), 1, "the Publora key, moved");
    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();
    assert_eq!(count(&db, "org_secrets"), 0);
    assert_eq!(count(&db, "publora_keys"), 0);
}

// A member's settings belong to their membership: only a member has them, and they go when the
// member leaves. What each value may be is the code's to check (0068 dropped the CHECKs).
#[test]
fn keeps_a_members_settings_with_their_membership() {
    let db = with_jane_at_acme();
    let insert_settings = |member: &str| {
        db.execute(
            "INSERT INTO member_settings (org_id, member_id, model, daily_limit, auto_react,
                                          auto_repost, scheduling, advanced, updated_at)
             VALUES ('acme', ?1, 'claude-opus-5-5', 3, 0, 0, 1, 0, 1)",
            params![member],
        )
    };

    assert!(insert_settings("omar").is_err(), "omar is no member");
    assert!(insert_settings("jane").is_ok());
    assert!(insert_settings("jane").is_err(), "one row per member");

    db.execute("DELETE FROM members WHERE user_id = 'jane'", [])
        .unwrap();
    assert_eq!(count(&db, "member_settings"), 0);
}

// --- usage and researches ------------------------------------------------------------------

#[test]
fn keeps_a_runs_spending_once_per_source() {
    let db = with_a_scrape();
    let add = |id: &str, source: &str, leads: i64, active: i64| {
        db.execute(
            "INSERT INTO usage (id, org_id, run_id, source, leads, active, budget, returned,
                                created_at)
             VALUES (?1, 'acme', 'run', ?2, ?3, ?4, 100, 6, 1)",
            params![id, source, leads, active],
        )
    };

    assert!(add("a", "posts", 10, 3).is_ok());
    assert!(add("b", "posts", 10, 3).is_err(), "once per source");
    assert!(
        add("c", "comments", 3, 4).is_err(),
        "more active than checked"
    );
    assert!(add("d", "comments", 10, 2).is_ok());

    db.execute("DELETE FROM runs WHERE id = 'run'", []).unwrap();
    assert_eq!(count(&db, "usage"), 0);
}

#[test]
fn records_a_research_of_a_profile() {
    let db = with_jane_at_acme();
    let add = |id: &str, profile: &str| {
        db.execute(
            "INSERT INTO researches (id, org_id, member_id, profile_url, details, posts, comments,
                                     returned, created_at)
             VALUES (?1, 'acme', 'jane', ?2, 1, 10, 0, 7, 1)",
            params![id, profile],
        )
    };

    assert!(add("a", "https://www.linkedin.com/in/jane-doe").is_ok());
    assert!(add("b", "https://example.com/jane").is_err());
}

#[test]
fn records_a_company_lookup_and_its_cost() {
    let db = with_jane_at_acme();
    let add = |id: &str, page: &str, cost: f64| {
        db.execute(
            "INSERT INTO company_lookups (id, org_id, member_id, linkedin_url, cost_usd, created_at)
             VALUES (?1, 'acme', 'jane', ?2, ?3, 1)",
            params![id, page, cost],
        )
    };

    assert!(add("a", "https://www.linkedin.com/company/neuodev", 0.004).is_ok());
    assert!(
        add("b", "https://www.linkedin.com/in/jane-doe", 0.004).is_err(),
        "a company's"
    );
    assert!(add("c", "https://www.linkedin.com/company/neuodev", -0.004).is_err());
}

// --- schedules -----------------------------------------------------------------------------

/// Schedules `part` of proposal `p` for jane, as `id`, in `status`: a like, a repost, or the
/// comment "Well said!".
fn add_schedule(db: &Connection, id: &str, part: &str, status: &str) -> rusqlite::Result<usize> {
    let (reaction, text) = match part {
        "reaction" => (Some("like"), None),
        "comment" => (None, Some("Well said!")),
        _ => (None, None),
    };
    let error = (status == "failed").then_some("Publora is down");
    db.execute(
        "INSERT INTO schedules (id, org_id, member_id, proposal_id, part, reaction, text, due_at,
                                status, error, created_at, updated_at)
         VALUES (?1, 'acme', 'jane', 'p', ?2, ?3, ?4, 5, ?5, ?6, 1, 1)",
        params![id, part, reaction, text, status, error],
    )
}

#[test]
fn keeps_one_part_of_a_kind_waiting_per_proposal() {
    let db = with_a_proposal();

    assert!(add_schedule(&db, "a", "reaction", "scheduled").is_ok());
    assert!(add_schedule(&db, "b", "reaction", "sending").is_err());
    assert!(add_schedule(&db, "c", "comment", "scheduled").is_ok());
    // Once it is no longer waiting, the part may be scheduled again.
    db.execute(
        "UPDATE schedules SET status = 'cancelled' WHERE id = 'a'",
        [],
    )
    .unwrap();
    assert!(add_schedule(&db, "d", "reaction", "scheduled").is_ok());
    assert!(add_schedule(&db, "e", "reaction", "failed").is_ok());
}

#[test]
fn keeps_a_schedule_done_as_an_engagement_that_exists() {
    let db = with_a_proposal();
    add_schedule(&db, "a", "reaction", "scheduled").unwrap();
    let set_schedule = |assignments: &str| {
        db.execute(
            &format!("UPDATE schedules SET {assignments} WHERE id = 'a'"),
            [],
        )
    };

    assert!(
        set_schedule("status = 'done', engagement_id = 'nowhere'").is_err(),
        "an engagement that does not exist"
    );
    add_engagement(&db, "liked", "jane", "reaction", Some("like")).unwrap();
    assert!(set_schedule("status = 'done', engagement_id = 'liked'").is_ok());
    assert!(add_schedule(&db, "b", "reaction", "scheduled").is_ok());
    assert!(
        set_schedule("status = 'scheduled'").is_err(),
        "two of a part waiting"
    );
}

#[test]
fn counts_no_attempts_for_a_schedule_until_one_fails_in_passing() {
    let db = with_a_proposal();
    add_schedule(&db, "a", "reaction", "scheduled").unwrap();

    let attempts: i64 = db
        .query_row("SELECT attempts FROM schedules WHERE id = 'a'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(attempts, 0);
}

#[test]
fn removes_an_activitys_schedules_with_it() {
    let db = with_a_proposal();
    add_engagement(&db, "liked", "jane", "reaction", Some("like")).unwrap();
    add_schedule(&db, "a", "reaction", "scheduled").unwrap();
    db.execute(
        "UPDATE schedules SET status = 'done', engagement_id = 'liked' WHERE id = 'a'",
        [],
    )
    .unwrap();
    add_schedule(&db, "b", "comment", "scheduled").unwrap();

    db.execute("DELETE FROM activities WHERE id = 'a'", [])
        .unwrap();

    for table in ["proposals", "schedules", "engagements"] {
        assert_eq!(count(&db, table), 0, "{table}");
    }
}

// --- imports -------------------------------------------------------------------------------

fn add_import(db: &Connection, id: &str, device: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO imports (id, org_id, member_id, device, status, created_at, updated_at)
         VALUES (?1, 'acme', 'jane', ?2, 'importing', 1, 1)",
        params![id, device],
    )
}

#[test]
fn keeps_one_import_per_member_org_and_device() {
    let db = with_jane_at_acme();

    assert!(add_import(&db, "a", "Jane's Mac").is_ok());
    assert!(
        add_import(&db, "b", "Jane's Mac").is_err(),
        "the same device"
    );
    assert!(add_import(&db, "c", "Jane's PC").is_ok());
    assert!(add_import(&db, "d", "").is_err(), "no device");
    assert!(
        db.execute("UPDATE imports SET status = 'done' WHERE id = 'a'", [])
            .is_err(),
        "done, with no time"
    );
    assert!(
        db.execute(
            "UPDATE imports SET status = 'done', finished_at = 2 WHERE id = 'a'",
            []
        )
        .is_ok()
    );
}

#[test]
fn records_a_row_mapped_or_left_out_with_why_and_forgets_it_with_its_import() {
    let db = with_jane_at_acme();
    add_import(&db, "i", "Jane's Mac").unwrap();
    let record = |local: &str, remote: Option<&str>, reason: Option<&str>| {
        db.execute(
            "INSERT INTO import_ids (import_id, name, local_id, remote_id, reason)
             VALUES ('i', 'leads', ?1, ?2, ?3)",
            params![local, remote, reason],
        )
    };
    let progress = |name: &str| {
        db.execute(
            "INSERT INTO import_tables (import_id, name, last, sent, updated_at)
             VALUES ('i', ?1, 'x', 1, 1)",
            [name],
        )
    };

    assert!(record("a", Some("org-lead"), None).is_ok());
    assert!(record("b", None, Some("not a LinkedIn profile")).is_ok());
    assert!(record("c", None, None).is_err(), "neither");
    assert!(record("d", Some("x"), Some("why")).is_err(), "both");
    assert!(progress("activity-tags").is_ok());
    assert!(progress("message-images").is_ok(), "rebuilt for the chats");
    assert!(progress("activity_tags").is_err(), "kebab-case");

    db.execute("DELETE FROM members WHERE user_id = 'jane'", [])
        .unwrap();
    for table in ["imports", "import_tables", "import_ids"] {
        assert_eq!(count(&db, table), 0, "{table}");
    }
}

// --- chats and knowledge -------------------------------------------------------------------

#[test]
fn keeps_a_tool_calls_fields_to_tool_messages_and_a_page_whole() {
    let db = with_jane_at_acme();
    db.execute(
        "INSERT INTO chats (id, org_id, member_id, created_at, updated_at)
         VALUES ('c', 'acme', 'jane', 1, 1)",
        [],
    )
    .unwrap();
    let message = |id: &str,
                   role: &str,
                   input: Option<&str>,
                   status: Option<&str>,
                   page: (Option<&str>, Option<&str>)| {
        db.execute(
            "INSERT INTO messages (id, org_id, chat_id, role, text, tool_input, tool_status,
                                   page_title, page_url, created_at)
             VALUES (?1, 'acme', 'c', ?2, 'Hi', ?3, ?4, ?5, ?6, 1)",
            params![id, role, input, status, page.0, page.1],
        )
    };

    assert!(message("1", "user", None, None, (None, None)).is_ok());
    assert!(message("2", "tool", Some("{}"), Some("running"), (None, None)).is_ok());
    assert!(
        message("3", "tool", None, Some("running"), (None, None)).is_err(),
        "no input"
    );
    assert!(
        message("4", "user", None, Some("done"), (None, None)).is_err(),
        "not a tool"
    );
    assert!(message("5", "tool", Some("not json"), Some("done"), (None, None)).is_err());
    assert!(
        message("6", "user", None, None, (Some("Jane"), None)).is_err(),
        "half a page"
    );

    // What a message references: snapshots as a JSON array, none ("[]") by default.
    let attached = |id: &str, attachments: &str| {
        db.execute(
            "INSERT INTO messages (id, org_id, chat_id, role, text, attachments, created_at)
             VALUES (?1, 'acme', 'c', 'user', 'Hi', ?2, 1)",
            params![id, attachments],
        )
    };
    assert!(attached("7", r#"[{"kind":"idea","id":"i1","body":"Hi"}]"#).is_ok());
    assert!(attached("8", "[]").is_ok());
    assert!(attached("9", "not json").is_err(), "JSON");
    assert!(attached("10", r#"{"kind":"idea"}"#).is_err(), "an array");
    let none: String = db
        .query_row(
            "SELECT attachments FROM messages WHERE id = '1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(none, "[]");

    // A compaction (0032): its summary as its text, with the tokens before and after; only it.
    let compaction = |id: &str, role: &str, before: Option<i64>, after: Option<i64>| {
        db.execute(
            "INSERT INTO messages (id, org_id, chat_id, role, text, tokens_before, tokens_after,
                                   created_at)
             VALUES (?1, 'acme', 'c', ?2, 'The chat so far.', ?3, ?4, 1)",
            params![id, role, before, after],
        )
    };
    assert!(compaction("11", "compaction", Some(26_666), Some(6_760)).is_ok());
    assert!(
        compaction("12", "compaction", None, Some(6_760)).is_err(),
        "no tokens before"
    );
    assert!(
        compaction("13", "claude", Some(1), Some(1)).is_err(),
        "an answer's no compaction"
    );
    assert!(
        compaction("14", "compaction", Some(-1), Some(1)).is_err(),
        "no negative tokens"
    );

    // A file sent with a message: a name with no folder in it, a type, 1 byte to 10 MB, one per
    // place in its message.
    let file = |id: &str, position: i64, name: &str, bytes: i64| {
        db.execute(
            "INSERT INTO message_files (id, org_id, message_id, position, name, media_type, bytes)
             VALUES (?1, 'acme', '1', ?2, ?3, 'application/pdf', ?4)",
            params![id, position, name, bytes],
        )
    };
    assert!(file("f1", 0, "Q3 deck.pdf", 482_113).is_ok());
    assert!(file("f2", 0, "Other.pdf", 1).is_err(), "one per place");
    assert!(file("f3", 1, "notes/q3.md", 1).is_err(), "a folder");
    assert!(file("f4", 1, "", 1).is_err(), "a name");
    assert!(file("f5", 1, "big.pdf", 10_485_761).is_err(), "over 10 MB");
    assert!(file("f6", 1, "empty.pdf", 0).is_err(), "no bytes");
}

#[test]
fn keeps_a_members_chats_links_and_files_with_their_membership() {
    let db = with_jane_at_acme();
    db.execute_batch(
        "INSERT INTO chats (id, org_id, member_id, created_at, updated_at)
         VALUES ('c', 'acme', 'jane', 1, 1);
         INSERT INTO links (id, org_id, member_id, url, file, fetched_at, created_at)
         VALUES ('l', 'acme', 'jane', 'https://janedoe.com', 'l.md', 1, 1);
         INSERT INTO knowledge_files (org_id, member_id, name, bytes, updated_at)
         VALUES ('acme', 'jane', 'cv.pdf', 10, 1);",
    )
    .unwrap();
    let file = |name: &str| {
        db.execute(
            "INSERT INTO knowledge_files (org_id, member_id, name, bytes, updated_at)
             VALUES ('acme', 'jane', ?1, 10, 1)",
            [name],
        )
    };
    assert!(file("../cv.pdf").is_err());
    assert!(file(".env").is_err());

    db.execute(
        "DELETE FROM members WHERE org_id = 'acme' AND user_id = 'jane'",
        [],
    )
    .unwrap();

    assert_eq!(count(&db, "chats"), 0);
    assert_eq!(count(&db, "links"), 0);
    assert_eq!(count(&db, "knowledge_files"), 0);
}

// --- ideas and content tags ------------------------------------------------------------------

/// Jane at Acme with a group, "New", and an idea in it, "a"; and Globex, another org, with a
/// group of its own.
fn with_an_idea() -> Connection {
    let db = with_jane_at_acme();
    add_org(&db, "globex", "Globex").unwrap();
    db.execute_batch(
        "INSERT INTO idea_groups (id, org_id, name, position, created_at, updated_at)
         VALUES ('new', 'acme', 'New', 0, 1, 1), ('other', 'globex', 'New', 0, 1, 1);
         INSERT INTO ideas (id, org_id, group_id, position, created_by, body, created_at,
                            updated_at)
         VALUES ('a', 'acme', 'new', 0, 'jane', 'Why we hire slowly', 1, 1);",
    )
    .unwrap();
    db
}

#[test]
fn keeps_an_ideas_comments_in_threads_until_the_idea_goes() {
    let db = with_an_idea();
    let comment = |id: &str, org: &str, parent: Option<&str>, body: &str| {
        db.execute(
            "INSERT INTO idea_comments (id, org_id, idea_id, parent_id, created_by, body,
                                        created_at, updated_at)
             VALUES (?1, ?2, 'a', ?3, 'jane', ?4, 5, 5)",
            params![id, org, parent, body],
        )
    };

    assert!(comment("c1", "acme", None, "Lead with the number.").is_ok());
    assert!(
        comment("c2", "acme", Some("c1"), "Agreed.").is_ok(),
        "a reply"
    );
    assert!(
        comment("c3", "globex", None, "Not theirs").is_err(),
        "Globex's"
    );
    assert!(comment("c4", "acme", None, " untrimmed").is_err());
    assert!(comment("c5", "acme", Some("c5"), "To itself").is_err());
    assert!(comment("c6", "acme", Some("nothing"), "To none").is_err());

    db.execute("DELETE FROM idea_comments WHERE id = 'c1'", [])
        .unwrap();
    assert_eq!(count(&db, "idea_comments"), 0, "the thread goes whole");
    comment("c7", "acme", None, "Again.").unwrap();
    db.execute("DELETE FROM ideas WHERE id = 'a'", []).unwrap();
    assert_eq!(count(&db, "idea_comments"), 0, "with the idea");
}

fn add_idea(db: &Connection, id: &str, group: &str, body: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO ideas (id, org_id, group_id, position, created_by, body, created_at,
                            updated_at)
         VALUES (?1, 'acme', ?2, 1, 'jane', ?3, 1, 1)",
        params![id, group, body],
    )
}

#[test]
fn names_a_tag_or_group_once_per_org_whatever_its_case() {
    let db = with_an_idea();
    let tag = |id: &str, org: &str, name: &str| {
        db.execute(
            "INSERT INTO content_tags (id, org_id, name, created_at, updated_at)
             VALUES (?1, ?2, ?3, 1, 1)",
            params![id, org, name],
        )
    };
    let group = |id: &str, name: &str| {
        db.execute(
            "INSERT INTO idea_groups (id, org_id, name, position, created_at, updated_at)
             VALUES (?1, 'acme', ?2, 1, 1, 1)",
            params![id, name],
        )
    };

    assert!(tag("t1", "acme", "Hiring").is_ok());
    assert!(
        tag("t2", "acme", "hiring").is_err(),
        "the same, whatever its case"
    );
    assert!(tag("t3", "globex", "Hiring").is_ok(), "another org's");
    assert!(tag("t4", "acme", " Founders").is_err(), "untrimmed");
    assert!(tag("t5", "acme", "").is_err());
    assert!(tag("t6", "acme", &"x".repeat(41)).is_err());
    assert!(group("g1", "Drafting").is_ok());
    assert!(group("g2", "NEW").is_err(), "Acme has New");
    assert!(group("g3", "").is_err());
}

#[test]
fn keeps_an_idea_in_a_group_of_its_own_org_until_it_moves() {
    let db = with_an_idea();

    assert!(add_idea(&db, "b", "new", "An outline\n\n- one\n- two").is_ok());
    assert!(add_idea(&db, "c", "other", "Globex's group").is_err());
    assert!(add_idea(&db, "d", "new", " untrimmed").is_err());
    assert!(add_idea(&db, "e", "new", "").is_err());
    assert!(add_idea(&db, "f", "new", &"x".repeat(20_001)).is_err());
    assert!(
        db.execute("DELETE FROM idea_groups WHERE id = 'new'", [])
            .is_err(),
        "its ideas move first"
    );
}

#[test]
fn links_an_idea_to_its_own_orgs_tags_and_refs_and_drops_them_with_it() {
    let db = with_an_idea();
    add_ref(&db, "r", "urn:li:activity:1").unwrap();
    db.execute_batch(
        "INSERT INTO content_tags (id, org_id, name, created_at, updated_at)
         VALUES ('t', 'acme', 'Hiring', 1, 1), ('g', 'globex', 'Hiring', 1, 1);",
    )
    .unwrap();
    let tag = |tag: &str| {
        db.execute(
            "INSERT INTO idea_tags (org_id, idea_id, tag_id) VALUES ('acme', 'a', ?1)",
            [tag],
        )
    };
    let link = |org: &str| {
        db.execute(
            "INSERT INTO idea_refs (org_id, idea_id, ref_id) VALUES (?1, 'a', 'r')",
            [org],
        )
    };

    assert!(tag("t").is_ok());
    assert!(tag("t").is_err(), "once");
    assert!(tag("g").is_err(), "Globex's tag");
    assert!(link("globex").is_err(), "as another org");
    assert!(link("acme").is_ok());

    db.execute("DELETE FROM refs WHERE id = 'r'", []).unwrap();
    assert_eq!(count(&db, "idea_refs"), 0, "a removed ref leaves the idea");
    assert_eq!(count(&db, "ideas"), 1);
    db.execute("DELETE FROM ideas WHERE id = 'a'", []).unwrap();
    assert_eq!(count(&db, "idea_tags"), 0);

    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();
    assert_eq!(count(&db, "content_tags"), 1, "Globex's stays");
    assert_eq!(count(&db, "idea_groups"), 1);
}

// --- refs, widened -------------------------------------------------------------------------

/// Adds a ref of `kind` to Acme with the columns `columns` set to `values` (SQL literals), past
/// the ones every ref has.
fn add_kind(db: &Connection, id: &str, kind: &str, columns: &str, values: &str) -> bool {
    db.execute(
        &format!(
            "INSERT INTO refs (id, org_id, saved_by, kind, created_at, updated_at{columns})
             VALUES (?1, 'acme', 'jane', ?2, 1, 1{values})"
        ),
        params![id, kind],
    )
    .is_ok()
}

#[test]
fn makes_todays_refs_posts_and_keeps_the_ideas_they_go_with() {
    let db = empty();
    migrate(&db, |name| name < "0018");
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_org(&db, "acme", "Acme").unwrap();
    db.execute_batch(
        "INSERT INTO refs (id, org_id, saved_by, urn, url, text, page_url, note, created_at,
                           updated_at)
         VALUES ('r', 'acme', 'jane', 'urn:li:activity:1', 'https://www.linkedin.com/feed/update/x',
                 'Why we hire slowly', 'https://www.linkedin.com/feed/', 'Open like this', 1, 2);
         INSERT INTO idea_groups (id, org_id, name, position, created_at, updated_at)
         VALUES ('new', 'acme', 'New', 0, 1, 1);
         INSERT INTO ideas (id, org_id, group_id, position, created_by, body, created_at,
                            updated_at)
         VALUES ('a', 'acme', 'new', 0, 'jane', 'Hiring', 1, 1);
         INSERT INTO idea_refs (org_id, idea_id, ref_id) VALUES ('acme', 'a', 'r');",
    )
    .unwrap();

    migrate(&db, |name| name >= "0018");

    let kept: (String, String, String, String) = db
        .query_row(
            "SELECT kind, urn, text, note FROM refs WHERE id = 'r'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        kept,
        (
            "linkedin-post".to_string(),
            "urn:li:activity:1".to_string(),
            "Why we hire slowly".to_string(),
            "Open like this".to_string()
        )
    );
    assert_eq!(count(&db, "idea_refs"), 1, "the idea keeps its ref");
    db.execute("DELETE FROM refs WHERE id = 'r'", []).unwrap();
    assert_eq!(count(&db, "idea_refs"), 0, "still dropped with the ref");
}

#[test]
fn keeps_to_each_kind_of_ref_what_it_has() {
    let db = with_jane_at_acme();
    let post = ", urn, url";
    let link = ", url";

    assert!(add_kind(
        &db,
        "p",
        "linkedin-post",
        post,
        ", 'urn:li:activity:1', 'https://l/1'"
    ));
    assert!(
        !add_kind(&db, "p2", "linkedin-post", link, ", 'https://l/2'"),
        "no URN"
    );
    assert!(add_kind(
        &db,
        "l",
        "link",
        ", url, title, site, image_url, page_length",
        ", 'https://acme.com/a', 'Hiring', 'Acme', 'https://acme.com/a.png', 1200"
    ));
    assert!(!add_kind(&db, "l2", "link", "", ""), "no address");
    assert!(
        !add_kind(
            &db,
            "l3",
            "link",
            post,
            ", 'urn:li:activity:2', 'https://l/3'"
        ),
        "a URN"
    );
    assert!(
        !add_kind(
            &db,
            "l4",
            "link",
            ", url, author_name",
            ", 'https://l/4', 'Jane'"
        ),
        "an author"
    );
    assert!(!add_kind(
        &db,
        "l5",
        "link",
        ", url, page_length",
        ", 'https://l/5', 0"
    ));
    assert!(add_kind(
        &db,
        "t",
        "text",
        ", text",
        ", 'Hire slowly, fire fast'"
    ));
    assert!(add_kind(
        &db,
        "t2",
        "text",
        ", text, url",
        ", 'Hire slowly', 'https://book.com'"
    ));
    assert!(!add_kind(&db, "t3", "text", "", ""), "no words");
    assert!(
        !add_kind(&db, "t4", "text", ", text, title", ", 'Words', 'A title'"),
        "a title"
    );
    assert!(
        !add_kind(&db, "x", "quote", ", text", ", 'Words'"),
        "no such kind"
    );
}

#[test]
fn saves_a_link_once_per_org_and_a_text_as_often_as_wanted() {
    let db = with_jane_at_acme();
    let link = |id: &str| add_kind(&db, id, "link", ", url", ", 'https://acme.com/a'");
    let text = |id: &str| add_kind(&db, id, "text", ", text", ", 'Hire slowly'");

    assert!(link("a"));
    assert!(!link("b"), "that address is saved");
    assert!(text("c"));
    assert!(text("d"));
}

#[test]
fn keeps_a_ref_of_an_activity_once_the_activity_is_gone() {
    let db = with_a_scrape();
    add_activity(&db, "act", "post", "1", None).unwrap();
    let saved = |id: &str, activity: &str| {
        add_kind(
            &db,
            id,
            "linkedin-post",
            ", urn, url, activity_id",
            &format!(", 'urn:li:activity:{id}', 'https://l/{id}', '{activity}'"),
        )
    };

    assert!(saved("1", "act"));
    assert!(!saved("2", "missing"), "no such activity");
    assert!(
        !add_kind(&db, "3", "text", ", text, activity_id", ", 'Words', 'act'"),
        "only a post comes from an activity"
    );

    db.execute("DELETE FROM leads WHERE id = 'lead'", [])
        .unwrap();
    assert_eq!(count(&db, "activities"), 0);
    let activity: Option<String> = db
        .query_row("SELECT activity_id FROM refs WHERE id = '1'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(activity, None, "the ref stays, without it");
}

#[test]
fn tags_a_ref_only_with_its_orgs_tags_and_drops_them_with_it() {
    let db = with_jane_at_acme();
    add_org(&db, "globex", "Globex").unwrap();
    add_ref(&db, "r", "urn:li:activity:1").unwrap();
    db.execute_batch(
        "INSERT INTO content_tags (id, org_id, name, created_at, updated_at)
         VALUES ('t', 'acme', 'Hiring', 1, 1), ('g', 'globex', 'Hiring', 1, 1);",
    )
    .unwrap();
    let tag = |tag: &str| {
        db.execute(
            "INSERT INTO ref_tags (org_id, ref_id, tag_id) VALUES ('acme', 'r', ?1)",
            [tag],
        )
    };

    assert!(tag("t").is_ok());
    assert!(tag("t").is_err(), "once");
    assert!(tag("g").is_err(), "Globex's tag");

    db.execute("DELETE FROM content_tags WHERE id = 't'", [])
        .unwrap();
    assert_eq!(count(&db, "ref_tags"), 0, "a removed tag leaves the ref");
    tag("t").unwrap_err();
    db.execute(
        "INSERT INTO content_tags (id, org_id, name, created_at, updated_at)
         VALUES ('t2', 'acme', 'Pricing', 1, 1)",
        [],
    )
    .unwrap();
    tag("t2").unwrap();
    db.execute("DELETE FROM refs WHERE id = 'r'", []).unwrap();
    assert_eq!(count(&db, "ref_tags"), 0);
}

// --- assets --------------------------------------------------------------------------------

/// Adds to Acme an asset of `kind`, `mime` and `bytes`, uploaded.
fn add_asset(db: &Connection, id: &str, kind: &str, mime: &str, bytes: i64) -> bool {
    db.execute(
        "INSERT INTO assets (id, org_id, created_by, kind, name, mime, bytes, purpose, source,
                             created_at, updated_at)
         VALUES (?1, 'acme', 'jane', ?2, 'team.png', ?3, ?4, 'content', 'upload', 1, 1)",
        params![id, kind, mime, bytes],
    )
    .is_ok()
}

/// The bytes of the largest asset: 1 GB, as packages/core's `MAX_BYTES`.
const ASSET_MAX_BYTES: i64 = 1024 * 1024 * 1024;

#[test]
fn asks_each_asset_what_it_is_for() {
    let db = with_jane_at_acme();
    assert!(
        db.execute(
            "INSERT INTO assets (id, org_id, created_by, kind, name, mime, bytes, source,
                                 created_at, updated_at)
             VALUES ('f', 'acme', 'jane', 'image', 'a.png', 'image/png', 1, 'upload', 1, 1)",
            [],
        )
        .is_err(),
        "every asset says what it is for"
    );
}

/// Since 0067, an asset's rules (its kind by its type, its size, its purpose…) are the code's
/// (src/assets.rs): the table holds a video of 1 GB, and drops an asset's tags with it.
#[test]
fn holds_an_asset_up_to_1_gb_and_drops_its_tags_with_it() {
    let db = with_jane_at_acme();

    assert!(add_asset(&db, "a", "image", "image/png", 1));
    assert!(add_asset(&db, "b", "video", "video/mp4", ASSET_MAX_BYTES));
    assert!(
        !add_asset(&db, "a", "file", "application/pdf", 10),
        "an id once"
    );

    db.execute(
        "INSERT INTO content_tags (id, org_id, name, created_at, updated_at)
         VALUES ('t', 'acme', 'Hiring', 1, 1)",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO asset_tags (org_id, asset_id, tag_id) VALUES ('acme', 'a', 't')",
        [],
    )
    .unwrap();
    db.execute("DELETE FROM assets WHERE id = 'a'", []).unwrap();
    assert_eq!(count(&db, "asset_tags"), 0);
    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();
    assert_eq!(count(&db, "assets"), 0);
}

/// 0067 rebuilds `assets`: dropping the old one would take with it each row that holds an asset
/// (its tags, a publication's media, a file ref) and each that holds such a ref (its idea, its
/// tags, its publication); all are there after, and a text ref, untouched, too.
#[test]
fn keeps_what_holds_an_asset_through_0067() {
    let db = empty();
    migrate(&db, |name| name < "0067");
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_org(&db, "acme", "Acme").unwrap();
    add_member(&db, "acme", "jane", "admin").unwrap();
    assert!(add_asset(&db, "a", "video", "video/mp4", 1000));
    db.execute_batch(
        "INSERT INTO idea_groups (id, org_id, name, position, created_at, updated_at)
         VALUES ('new', 'acme', 'New', 0, 1, 1);
         INSERT INTO ideas (id, org_id, group_id, position, created_by, body, created_at,
                            updated_at)
         VALUES ('i', 'acme', 'new', 0, 'jane', 'Hiring', 1, 1);
         INSERT INTO content_tags (id, org_id, name, created_at, updated_at)
         VALUES ('t', 'acme', 'Hiring', 1, 1);
         INSERT INTO asset_tags (org_id, asset_id, tag_id) VALUES ('acme', 'a', 't');
         INSERT INTO refs (id, org_id, saved_by, kind, asset_id, created_at, updated_at)
         VALUES ('f', 'acme', 'jane', 'file', 'a', 1, 1);
         INSERT INTO refs (id, org_id, saved_by, kind, text, created_at, updated_at)
         VALUES ('r', 'acme', 'jane', 'text', 'Hire slowly', 1, 1);
         INSERT INTO idea_refs (org_id, idea_id, ref_id) VALUES ('acme', 'i', 'f');
         INSERT INTO ref_tags (org_id, ref_id, tag_id) VALUES ('acme', 'f', 't');
         INSERT INTO publication_sources (org_id, publication_id, created_by, idea_id, created_at)
         VALUES ('acme', 'g1', 'jane', 'i', 1);
         INSERT INTO publication_refs (org_id, publication_id, ref_id) VALUES ('acme', 'g1', 'f');
         INSERT INTO publication_assets (org_id, publication_id, media_id, asset_id)
         VALUES ('acme', 'g1', 'm1', 'a');",
    )
    .unwrap();

    migrate(&db, |name| name >= "0067");

    let bytes: i64 = db
        .query_row("SELECT bytes FROM assets WHERE id = 'a'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(bytes, 1000, "the asset, as it was");
    for table in [
        "asset_tags",
        "publication_assets",
        "idea_refs",
        "ref_tags",
        "publication_refs",
    ] {
        assert_eq!(count(&db, table), 1, "{table} kept");
    }
    assert_eq!(count(&db, "refs"), 2, "the file ref and the text ref");
    assert!(add_asset(&db, "b", "video", "video/mp4", ASSET_MAX_BYTES));
    db.execute("DELETE FROM assets WHERE id = 'a'", []).unwrap();
    assert_eq!(
        count(&db, "refs"),
        1,
        "the file ref goes with its asset, as before"
    );
    assert_eq!(
        count(&db, "asset_tags") + count(&db, "publication_assets"),
        0
    );
}

// --- file refs -----------------------------------------------------------------------------

#[test]
fn saves_a_file_once_per_asset_with_what_the_user_says_and_drops_it_with_the_asset() {
    let db = with_jane_at_acme();
    assert!(add_asset(&db, "a", "image", "image/png", 10));
    assert!(add_asset(&db, "b", "file", "application/pdf", 10));

    assert!(add_kind(
        &db,
        "f",
        "file",
        ", asset_id, title, url, source",
        ", 'a', 'Stripe''s pricing page', 'https://stripe.com/pricing', 'Stripe''s blog'"
    ));
    assert!(
        add_kind(&db, "f2", "file", ", asset_id", ", 'b'"),
        "a PDF, all it says optional"
    );
    assert!(
        !add_kind(&db, "f3", "file", ", asset_id", ", 'a'"),
        "an asset is one ref"
    );
    assert!(!add_kind(&db, "f4", "file", "", ""), "no asset");
    assert!(
        !add_kind(&db, "f5", "file", ", asset_id", ", 'nope'"),
        "not the org's asset"
    );
    assert!(
        !add_kind(&db, "f6", "file", ", asset_id, text", ", 'b', 'Words'"),
        "words of its own"
    );
    assert!(
        !add_kind(&db, "f7", "file", ", asset_id, site", ", 'b', 'Stripe'"),
        "a link's site"
    );
    assert!(
        !add_kind(&db, "i", "image", ", asset_id", ", 'b'"),
        "images are files now"
    );
    assert!(
        !add_kind(&db, "t", "text", ", text, source", ", 'Words', 'A book'"),
        "a source is a file's"
    );
    assert!(
        !add_kind(&db, "t2", "text", ", text, asset_id", ", 'Words', 'a'"),
        "an asset is a file's"
    );

    db.execute("DELETE FROM refs WHERE id = 'f'", []).unwrap();
    assert_eq!(count(&db, "assets"), 2, "removing the ref keeps the file");
    db.execute("DELETE FROM assets WHERE id = 'b'", []).unwrap();
    assert_eq!(count(&db, "refs"), 0, "the ref goes with its file");
}

#[test]
fn makes_image_refs_file_refs_keeping_what_they_said_their_tags_and_ideas() {
    let db = empty();
    migrate(&db, |name| name < "0021");
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_org(&db, "acme", "Acme").unwrap();
    assert!(add_asset(&db, "a", "image", "image/png", 10));
    db.execute_batch(
        "INSERT INTO refs (id, org_id, saved_by, kind, asset_id, title, source, created_at,
                           updated_at)
         VALUES ('i', 'acme', 'jane', 'image', 'a', 'Pricing', 'Stripe''s blog', 1, 2);
         INSERT INTO content_tags (id, org_id, name, created_at, updated_at)
         VALUES ('t', 'acme', 'Pricing', 1, 1);
         INSERT INTO ref_tags (org_id, ref_id, tag_id) VALUES ('acme', 'i', 't');",
    )
    .unwrap();

    migrate(&db, |name| name >= "0021");

    let kept: (String, String, String, String) = db
        .query_row(
            "SELECT kind, asset_id, title, source FROM refs WHERE id = 'i'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        kept,
        (
            "file".to_string(),
            "a".to_string(),
            "Pricing".to_string(),
            "Stripe's blog".to_string()
        )
    );
    assert_eq!(count(&db, "ref_tags"), 1, "the ref keeps its tag");
}

#[test]
fn rebuilds_refs_for_images_keeping_their_tags_and_ideas() {
    let db = empty();
    migrate(&db, |name| name < "0020");
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_org(&db, "acme", "Acme").unwrap();
    db.execute_batch(
        "INSERT INTO refs (id, org_id, saved_by, kind, url, title, page_length, created_at,
                           updated_at)
         VALUES ('r', 'acme', 'jane', 'link', 'https://acme.com/a', 'Hiring', 1200, 1, 2);
         INSERT INTO content_tags (id, org_id, name, created_at, updated_at)
         VALUES ('t', 'acme', 'Hiring', 1, 1);
         INSERT INTO ref_tags (org_id, ref_id, tag_id) VALUES ('acme', 'r', 't');
         INSERT INTO idea_groups (id, org_id, name, position, created_at, updated_at)
         VALUES ('new', 'acme', 'New', 0, 1, 1);
         INSERT INTO ideas (id, org_id, group_id, position, created_by, body, created_at,
                            updated_at)
         VALUES ('a', 'acme', 'new', 0, 'jane', 'Hiring', 1, 1);
         INSERT INTO idea_refs (org_id, idea_id, ref_id) VALUES ('acme', 'a', 'r');",
    )
    .unwrap();

    migrate(&db, |name| name >= "0020");

    // A link through both rebuilds, 0020's and 0021's, as it was.
    let kept: (String, String, i64) = db
        .query_row(
            "SELECT kind, title, page_length FROM refs WHERE id = 'r'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(kept, ("link".to_string(), "Hiring".to_string(), 1200));
    assert_eq!(count(&db, "ref_tags"), 1, "the ref keeps its tag");
    assert_eq!(count(&db, "idea_refs"), 1, "the idea keeps its ref");
    db.execute("DELETE FROM refs WHERE id = 'r'", []).unwrap();
    assert_eq!(count(&db, "ref_tags") + count(&db, "idea_refs"), 0);
}

// --- publications --------------------------------------------------------------------------

#[test]
fn keeps_what_publora_has_no_place_for_and_drops_it_with_the_publication() {
    let db = with_jane_at_acme();
    assert!(add_asset(&db, "a", "image", "image/png", 10));
    db.execute_batch(
        "INSERT INTO idea_groups (id, org_id, name, position, created_at, updated_at)
         VALUES ('new', 'acme', 'New', 0, 1, 1);
         INSERT INTO ideas (id, org_id, group_id, position, created_by, body, created_at,
                            updated_at)
         VALUES ('i', 'acme', 'new', 0, 'jane', 'Hiring', 1, 1);
         INSERT INTO content_tags (id, org_id, name, created_at, updated_at)
         VALUES ('t', 'acme', 'Hiring', 1, 1);
         INSERT INTO refs (id, org_id, saved_by, kind, text, created_at, updated_at)
         VALUES ('r', 'acme', 'jane', 'text', 'Hire slowly', 1, 1);
         INSERT INTO publication_sources (org_id, publication_id, created_by, idea_id, created_at)
         VALUES ('acme', 'g1', 'jane', 'i', 1);
         INSERT INTO publication_refs (org_id, publication_id, ref_id) VALUES ('acme', 'g1', 'r');
         INSERT INTO publication_tags (org_id, publication_id, tag_id) VALUES ('acme', 'g1', 't');
         INSERT INTO publication_assets (org_id, publication_id, media_id, asset_id)
         VALUES ('acme', 'g1', 'm1', 'a');",
    )
    .unwrap();

    assert!(
        db.execute(
            "INSERT INTO publication_refs (org_id, publication_id, ref_id)
             VALUES ('acme', 'g2', 'r')",
            [],
        )
        .is_err(),
        "a publication we know nothing of"
    );
    db.execute("DELETE FROM ideas WHERE id = 'i'", []).unwrap();
    let idea: Option<String> = db
        .query_row(
            "SELECT idea_id FROM publication_sources WHERE publication_id = 'g1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(idea, None, "the idea gone, the publication stays");

    db.execute(
        "DELETE FROM publication_sources WHERE publication_id = 'g1'",
        [],
    )
    .unwrap();
    let left = count(&db, "publication_refs")
        + count(&db, "publication_tags")
        + count(&db, "publication_assets");
    assert_eq!(left, 0, "its links go with it");
}

#[test]
fn keeps_the_pretend_publoras_posts_as_publora_would() {
    let db = with_jane_at_acme();
    let add = |id: &str, platforms: &str, media: &str| {
        db.execute(
            "INSERT INTO mock_publications (org_id, id, content, platforms, status, media,
                                            created_at, updated_at)
             VALUES ('acme', ?1, 'Hiring', ?2, 'draft', ?3, 1, 1)",
            params![id, platforms, media],
        )
        .is_ok()
    };
    assert!(add("g1", r#"["linkedin-mock-jane"]"#, "[]"));
    assert!(!add("g2", "linkedin-mock-jane", "[]"), "channels as a list");
    assert!(!add("g3", "[]", "{}"), "media as a list");
    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();
    assert_eq!(count(&db, "mock_publications"), 0);
}

// --- strategies ----------------------------------------------------------------------------

/// Keeps a version `number` of `member`'s strategy in `acme` (the org's when `None`), as `id`.
fn add_strategy(
    db: &Connection,
    id: &str,
    member: Option<&str>,
    number: i64,
    body: &str,
) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO strategies (id, org_id, member_id, number, body, created_by, created_at)
         VALUES (?1, 'acme', ?2, ?3, ?4, 'jane', 1)",
        params![id, member, number, body],
    )
}

#[test]
fn numbers_each_strategys_versions_once_the_orgs_and_each_members_apart() {
    let db = with_jane_at_acme();

    assert!(add_strategy(&db, "o1", None, 1, "{}").is_ok());
    assert!(
        add_strategy(&db, "o1-again", None, 1, "{}").is_err(),
        "the org's 1 once"
    );
    assert!(add_strategy(&db, "o2", None, 2, "{}").is_ok());
    assert!(
        add_strategy(&db, "j1", Some("jane"), 1, "{}").is_ok(),
        "jane's apart"
    );
    assert!(
        add_strategy(&db, "j0", Some("jane"), 0, "{}").is_err(),
        "from 1"
    );
}

#[test]
fn keeps_a_strategy_as_a_json_object() {
    let db = with_jane_at_acme();

    assert!(add_strategy(&db, "a", None, 1, r#"{"voice":{"tone":{"serious":1}}}"#).is_ok());
    assert!(add_strategy(&db, "b", None, 2, "[]").is_err(), "an object");
    assert!(add_strategy(&db, "c", None, 3, "{voice").is_err(), "JSON");
}

#[test]
fn keeps_a_members_strategy_with_their_membership_and_the_orgs_with_it() {
    let db = with_jane_at_acme();
    add_strategy(&db, "o1", None, 1, "{}").unwrap();
    add_strategy(&db, "j1", Some("jane"), 1, "{}").unwrap();
    assert!(
        add_strategy(&db, "x1", Some("omar"), 1, "{}").is_err(),
        "a member's only"
    );

    db.execute("DELETE FROM members WHERE user_id = 'jane'", [])
        .unwrap();
    assert_eq!(count(&db, "strategies"), 1, "the org's stays");
    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();
    assert_eq!(count(&db, "strategies"), 0);
}

#[test]
fn moves_a_members_instructions_into_their_strategy_through_0023() {
    let db = empty();
    migrate(&db, |name| name < "0023");
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_user(&db, "omar", "omar@example.com").unwrap();
    add_org(&db, "acme", "Acme").unwrap();
    add_member(&db, "acme", "jane", "admin").unwrap();
    add_member(&db, "acme", "omar", "member").unwrap();
    db.execute_batch(
        "INSERT INTO member_settings (org_id, member_id, instructions, auto_react, auto_repost,
                                      scheduling, advanced, updated_at)
         VALUES ('acme', 'jane', 'Write as me.', 0, 0, 1, 0, 42),
                ('acme', 'omar', NULL, 0, 0, 1, 0, 43);",
    )
    .unwrap();

    migrate(&db, |name| name >= "0023");

    let moved: Vec<(String, String, i64, String, i64)> = db
        .prepare("SELECT id, member_id, number, body, created_at FROM strategies")
        .unwrap()
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let [(id, member, number, body, at)] = moved.as_slice() else {
        panic!("jane's instructions alone move: {moved:?}");
    };
    assert_eq!(
        (member.as_str(), *number, body.as_str(), *at),
        ("jane", 1, r#"{"instructions":"Write as me."}"#, 42)
    );
    // A version 4 UUID: 8-4-4-4-12 lower-case hex digits, "4" first in the third group, one of
    // 8, 9, a, b first in the fourth.
    let groups: Vec<&str> = id.split('-').collect();
    assert_eq!(
        groups.iter().map(|group| group.len()).collect::<Vec<_>>(),
        [8, 4, 4, 4, 12],
        "{id}"
    );
    assert!(
        id.chars()
            .all(|c| c == '-' || c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    );
    assert!(
        groups[2].starts_with('4') && groups[3].starts_with(['8', '9', 'a', 'b']),
        "{id}"
    );

    let column = db.prepare("SELECT instructions FROM member_settings");
    assert!(column.is_err(), "kept in the strategy alone");
}

#[test]
fn keeps_the_strategies_a_proposal_was_written_to_while_they_last() {
    let db = with_a_proposal();
    add_strategy(&db, "o1", None, 1, "{}").unwrap();
    add_strategy(&db, "j1", Some("jane"), 1, "{}").unwrap();
    let written_to = |strategy: &str, member: &str| {
        db.execute(
            "UPDATE proposals SET strategy_id = ?1, member_strategy_id = ?2 WHERE id = 'p'",
            params![strategy, member],
        )
    };

    assert!(written_to("o1", "nowhere").is_err(), "a version that is");
    written_to("o1", "j1").unwrap();
    db.execute("DELETE FROM strategies WHERE id = 'o1'", [])
        .unwrap();

    let kept: (Option<String>, Option<String>) = db
        .query_row(
            "SELECT strategy_id, member_strategy_id FROM proposals WHERE id = 'p'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        kept,
        (None, Some("j1".to_string())),
        "a version gone, the proposal stays"
    );
}

// --- strategy_drafts ---------------------------------------------------------------------

#[test]
fn keeps_one_draft_a_strategy_and_lets_its_version_go() {
    let db = with_jane_at_acme();
    add_strategy(&db, "o1", None, 1, "{}").unwrap();
    let draft = |member: Option<&str>, body: &str, based_on: Option<&str>| {
        db.execute(
            "INSERT INTO strategy_drafts (org_id, member_id, body, based_on, updated_by, updated_at)
             VALUES ('acme', ?1, ?2, ?3, 'jane', 1)",
            params![member, body, based_on],
        )
    };

    assert!(draft(None, "[]", None).is_err(), "a JSON object");
    assert!(
        draft(Some("omar"), "{}", None).is_err(),
        "a member of the org's"
    );
    draft(None, "{}", Some("o1")).unwrap();
    assert!(draft(None, "{}", None).is_err(), "one for the org's");
    draft(Some("jane"), "{}", None).unwrap();

    db.execute("DELETE FROM strategies WHERE id = 'o1'", [])
        .unwrap();
    let based_on: Option<String> = db
        .query_row(
            "SELECT based_on FROM strategy_drafts WHERE member_id IS NULL",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(based_on, None, "its version gone, the draft stays");
    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();
    assert_eq!(count(&db, "strategy_drafts"), 0);
}

// --- channel_owners ----------------------------------------------------------------------

#[test]
fn keeps_one_owner_a_channel_the_org_or_a_member_of_it() {
    let db = with_jane_at_acme();
    add_user(&db, "omar", "omar@example.com").unwrap();
    add_member(&db, "acme", "omar", "member").unwrap();
    add_user(&db, "lina", "lina@example.com").unwrap();
    let own = |channel: &str, member: Option<&str>| {
        db.execute(
            "INSERT INTO channel_owners (org_id, channel, member_id, set_by, set_at)
             VALUES ('acme', ?1, ?2, 'jane', 1)",
            params![channel, member],
        )
    };

    assert!(
        own("linkedin-lina", Some("lina")).is_err(),
        "a member of the org's"
    );
    own("linkedin-acme", None).unwrap();
    own("linkedin-omar", Some("omar")).unwrap();
    assert!(own("linkedin-omar", None).is_err(), "one owner a channel");

    // Omar leaving takes his channel's owner with him; the org's own stays.
    db.execute(
        "DELETE FROM members WHERE org_id = 'acme' AND user_id = 'omar'",
        [],
    )
    .unwrap();
    assert_eq!(count(&db, "channel_owners"), 1);
    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();
    assert_eq!(count(&db, "channel_owners"), 0);
}

// --- publora_webhooks --------------------------------------------------------------------

#[test]
fn keeps_one_webhook_an_org_and_drops_it_with_the_org() {
    let db = with_jane_at_acme();
    let keep = |webhook: &str, sealed: &str| {
        db.execute(
            "INSERT INTO publora_webhooks (org_id, webhook_id, sealed, created_at)
             VALUES ('acme', ?1, ?2, 1)",
            params![webhook, sealed],
        )
    };

    assert!(keep("", "c2VhbGVk").is_err(), "Publora's id");
    assert!(keep("w1", "").is_err(), "its sealed secret");
    keep("w1", "c2VhbGVk").unwrap();
    assert!(keep("w2", "c2VhbGVk").is_err(), "one an org");

    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();
    assert_eq!(count(&db, "publora_webhooks"), 0);
}

// --- skills --------------------------------------------------------------------------------

/// Adds to Acme, by Jane, the skill `name` described as `description`, from `source` at `url`,
/// its archive `bytes` big; whether the table took it.
fn add_skill(
    db: &Connection,
    id: &str,
    name: &str,
    description: &str,
    (source, url, bytes): (&str, Option<&str>, i64),
) -> bool {
    db.execute(
        "INSERT INTO skills (id, org_id, created_by, updated_by, name, description, source,
                             source_url, enabled, scripts, version, bytes, created_at,
                             updated_at)
         VALUES (?1, 'acme', 'jane', 'jane', ?2, ?3, ?4, ?5, 1, 0, 'v1', ?6, 1, 1)",
        params![id, name, description, source, url, bytes],
    )
    .is_ok()
}

#[test]
fn keeps_a_skills_name_to_the_specs_and_one_of_each_name_an_org() {
    let db = with_jane_at_acme();
    let upload = ("upload", None, 10);
    let add = |id: &str, name: &str| add_skill(&db, id, name, "Reads PDFs.", upload);

    assert!(add("a", "pdf-processing"));
    assert!(add("b", &"x".repeat(64)));
    assert!(!add("c", "pdf-processing"), "one of each name an org");
    for (id, refused) in [
        ("d", ""),
        ("e", &"x".repeat(65) as &str),
        ("f", "PDF"),
        ("g", "pdf_x"),
        ("h", "-pdf"),
        ("i", "pdf-"),
        ("j", "pdf--x"),
    ] {
        assert!(!add(id, refused), "{refused}");
    }
}

#[test]
fn keeps_what_a_skill_says_of_itself_and_its_archive_within_limits() {
    let db = with_jane_at_acme();
    let upload = ("upload", None, 10);

    assert!(add_skill(&db, "a", "a", "Reads PDFs.", upload));
    assert!(add_skill(&db, "b", "b", &"é".repeat(1024), upload));
    assert!(!add_skill(&db, "c", "c", "", upload), "a description");
    assert!(!add_skill(&db, "d", "d", " Reads PDFs.", upload), "trimmed");
    assert!(!add_skill(&db, "e", "e", &"x".repeat(1025), upload));
    assert!(add_skill(
        &db,
        "f",
        "f",
        "Reads.",
        ("upload", None, 20_971_520)
    ));
    assert!(
        !add_skill(&db, "g", "g", "Reads.", ("upload", None, 20_971_521)),
        "20 MB"
    );
    assert!(!add_skill(&db, "h", "h", "Reads.", ("upload", None, 0)));
    assert!(
        !add_skill(&db, "i", "i", "Reads.", ("github", None, 10)),
        "from where"
    );
    assert!(add_skill(
        &db,
        "j",
        "j",
        "Reads.",
        (
            "github",
            Some("https://github.com/acme/skills/tree/main/j"),
            10
        )
    ));
    assert!(
        !add_skill(&db, "k", "k", "Reads.", ("zip", None, 10)),
        "no such source"
    );
    let note = |column: &str, value: &str| {
        db.execute(
            &format!("UPDATE skills SET {column} = ?1 WHERE id = 'a'"),
            [value],
        )
        .is_ok()
    };
    assert!(note("license", "Apache-2.0"));
    assert!(!note("license", &"x".repeat(201)));
    assert!(note("compatibility", "Requires Python 3"));
    assert!(!note("compatibility", " Requires Python 3"));
    assert!(!note("compatibility", &"x".repeat(501)));
    assert!(!note("enabled", "2"), "on or off");
    assert!(note("scripts", "1"));
    assert!(!note("scripts", "2"), "scripts or none");

    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();
    assert_eq!(count(&db, "skills"), 0);
}

// --- repositories --------------------------------------------------------------------------

/// Adds to Acme, by Jane, the repository `owner`/`name`, described as `description`; whether the
/// table took it.
fn add_repository(
    db: &Connection,
    id: &str,
    (owner, name): (&str, &str),
    description: &str,
    context: Option<&str>,
) -> bool {
    db.execute(
        "INSERT INTO repositories (id, org_id, owner, name, description, context, created_by,
                                   created_at, updated_at)
         VALUES (?1, 'acme', ?2, ?3, ?4, ?5, 'jane', 1, 1)",
        params![id, owner, name, description, context],
    )
    .is_ok()
}

#[test]
fn keeps_a_repository_by_githubs_names_once_an_org_whatever_its_case() {
    let db = with_jane_at_acme();
    let add = |id: &str, owner: &str, name: &str| {
        add_repository(&db, id, (owner, name), "The app.", None)
    };

    assert!(add("a", "acme", "app"));
    assert!(add("b", "Acme-Labs", "App.js_2"));
    assert!(!add("c", "ACME", "App"), "one of each, whatever its case");
    for (id, owner, name) in [
        ("d", "", "x"),
        ("e", &"a".repeat(40) as &str, "x"),
        ("f", "-acme", "x"),
        ("g", "acme-", "x"),
        ("h", "acme_labs", "x"),
        ("i", "acme", ""),
        ("j", "acme", ".."),
        ("k", "acme", "my app"),
        ("l", "acme", &"a".repeat(101)),
    ] {
        assert!(!add(id, owner, name), "{owner}/{name}");
    }
}

#[test]
fn keeps_what_is_said_of_a_repository_trimmed_and_within_limits() {
    let db = with_jane_at_acme();
    let add = |id: &str, description: &str, context: Option<&str>| {
        add_repository(&db, id, (id, "app"), description, context)
    };

    assert!(add("a", &"é".repeat(300), Some(&"é".repeat(4000))));
    assert!(!add("b", "", None), "a description");
    assert!(!add("c", " The app.", None), "trimmed");
    assert!(!add("d", &"x".repeat(301), None));
    assert!(!add("e", "The app.", Some("")), "null for no context");
    assert!(!add("f", "The app.", Some("Read main. ")), "trimmed");
    assert!(!add("g", "The app.", Some(&"x".repeat(4001))));

    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();
    assert_eq!(count(&db, "repositories"), 0);
}

/// Adds to Acme's repository "app" the diff `id` of PR `number`, by Jane, its status and the
/// columns that go with it given as SQL (`"'building', 'lease-1', NULL, NULL, NULL"`: status,
/// lease_id, groups, error, superseded_by); whether the table took it.
fn add_diff(db: &Connection, id: &str, number: i64, state: &str) -> bool {
    db.execute(
        &format!(
            "INSERT INTO diffs (id, org_id, repository_id, number, head_sha, base_sha, status,
                                lease_id, groups, error, superseded_by, started_by, layers, files,
                                created_at, updated_at)
             VALUES (?1, 'acme', 'app', ?2, '9f3c1d2', '1d5fe91', {state}, 'jane', '[]', 3, 5, 5)"
        ),
        params![id, number],
    )
    .is_ok()
}

#[test]
fn keeps_a_diff_whole_as_it_stands_and_one_under_way_per_pull_request() {
    let db = with_jane_at_acme();
    add_repository(&db, "app", ("acme", "app"), "The app.", None);
    let waiting = "'waiting', NULL, NULL, NULL, NULL";
    let building = "'building', 'lease-1', NULL, NULL, NULL";

    // What goes with each status, and nothing else.
    assert!(add_diff(&db, "d1", 118, waiting));
    assert!(add_diff(&db, "d2", 117, building));
    assert!(add_diff(&db, "d3", 116, "'built', NULL, '[]', NULL, NULL"));
    assert!(add_diff(
        &db,
        "d4",
        115,
        "'failed', NULL, NULL, 'Claude timed out', NULL"
    ));
    assert!(add_diff(
        &db,
        "d5",
        118,
        "'superseded', NULL, NULL, NULL, 'd1'"
    ));
    for (id, state) in [
        ("e1", "'building', NULL, NULL, NULL, NULL"),
        ("e2", "'waiting', 'lease-1', NULL, NULL, NULL"),
        ("e3", "'built', NULL, NULL, NULL, NULL"),
        ("e4", "'waiting', NULL, '[]', NULL, NULL"),
        ("e5", "'failed', NULL, NULL, NULL, NULL"),
        ("e6", "'superseded', NULL, NULL, NULL, NULL"),
        ("e7", "'built', NULL, '{}', NULL, NULL"),
        ("e8", "'done', NULL, NULL, NULL, NULL"),
    ] {
        assert!(!add_diff(&db, id, 200, state), "{id}: {state}");
    }

    // One under way per pull request: a second waiting or building one of #118 is refused.
    assert!(!add_diff(&db, "f1", 118, waiting), "one under way");
    assert!(!add_diff(&db, "f2", 118, building), "one under way");
    assert!(
        add_diff(&db, "f3", 116, waiting),
        "#116's last is built: one may start"
    );

    db.execute("DELETE FROM repositories WHERE id = 'app'", [])
        .unwrap();
    assert_eq!(count(&db, "diffs"), 0, "a repository goes with its diffs");
}

#[test]
fn keeps_a_members_viewed_files_once_each_until_the_repository_goes() {
    let db = with_jane_at_acme();
    add_repository(&db, "app", ("acme", "app"), "The app.", None);
    // Marks `path` of acme/app#118 viewed by jane, its change's hash `change`.
    let view = |path: &str, change: &str| {
        db.execute(
            "INSERT INTO pull_views (org_id, repository_id, number, user_id, path, change,
                                     viewed_at)
             VALUES ('acme', 'app', 118, 'jane', ?1, ?2, 0)",
            params![path, change],
        )
        .is_ok()
    };
    let hash = "a".repeat(64);

    assert!(view("api/src/lib.rs", &hash));
    assert!(!view("api/src/lib.rs", &hash), "once per file");
    assert!(!view("api/src/main.rs", "abc"), "a SHA-256 in hex");
    assert!(!view("", &hash), "a path");

    db.execute("DELETE FROM repositories WHERE id = 'app'", [])
        .unwrap();
    assert_eq!(
        count(&db, "pull_views"),
        0,
        "a repository goes with its views"
    );
}

/// Adds to acme/app#118, by Jane, the annotation `id` on `side`, lines `lines`, its comment `body`
/// and who resolved it and when (`resolved`); whether the table took it.
fn add_annotation(
    db: &Connection,
    id: &str,
    (side, lines): (&str, (i64, i64)),
    body: Option<&str>,
    resolved: (Option<&str>, Option<i64>),
) -> bool {
    db.execute(
        "INSERT INTO annotations (id, org_id, repository_id, number, path, side, start_line,
                                  end_line, commit_sha, body, created_by, created_at, updated_at,
                                  resolved_by, resolved_at)
         VALUES (?1, 'acme', 'app', 118, 'api/src/lib.rs', ?2, ?3, ?4, '9f3c1d2', ?5, 'jane', 5, 5,
                 ?6, ?7)",
        params![id, side, lines.0, lines.1, body, resolved.0, resolved.1],
    )
    .is_ok()
}

#[test]
fn keeps_an_annotation_on_lines_of_one_side_with_or_without_a_comment() {
    let db = with_jane_at_acme();
    add_repository(&db, "app", ("acme", "app"), "The app.", None);
    let open = (None, None);

    // Lines highlighted, commented, one line, the most lines, resolved.
    assert!(add_annotation(&db, "a1", ("head", (40, 42)), None, open));
    assert!(add_annotation(
        &db,
        "a2",
        ("base", (7, 7)),
        Some("Why?"),
        open
    ));
    assert!(add_annotation(&db, "a3", ("head", (1, 1000)), None, open));
    assert!(add_annotation(
        &db,
        "a4",
        ("head", (3, 4)),
        None,
        (Some("jane"), Some(9))
    ));

    for (id, side, lines, body, resolved) in [
        ("e1", "left", (1, 1), None, open),
        ("e2", "head", (0, 1), None, open),
        ("e3", "head", (5, 4), None, open),
        ("e4", "head", (1, 1001), None, open),
        ("e5", "head", (1, 1), Some(""), open),
        ("e6", "head", (1, 1), Some(" Why?"), open),
        ("e7", "head", (1, 1), None, (Some("jane"), None)),
        ("e8", "head", (1, 1), None, (None, Some(9))),
        ("e9", "head", (1, 1), None, (Some("nobody"), Some(9))),
    ] {
        assert!(
            !add_annotation(&db, id, (side, lines), body, resolved),
            "{id}"
        );
    }

    db.execute("DELETE FROM repositories WHERE id = 'app'", [])
        .unwrap();
    assert_eq!(
        count(&db, "annotations"),
        0,
        "a repository goes with its annotations"
    );
}

#[test]
fn keeps_an_annotations_replies_until_it_goes() {
    let db = with_jane_at_acme();
    add_repository(&db, "app", ("acme", "app"), "The app.", None);
    add_annotation(&db, "a1", ("head", (40, 42)), None, (None, None));
    // Replies `body` to annotation `annotation`, as Jane, as the reply `id`.
    let reply = |id: &str, annotation: &str, body: &str| {
        db.execute(
            "INSERT INTO annotation_replies (id, org_id, annotation_id, created_by, body,
                                             created_at, updated_at)
             VALUES (?1, 'acme', ?2, 'jane', ?3, 5, 5)",
            params![id, annotation, body],
        )
        .is_ok()
    };

    assert!(reply("p1", "a1", "Fixed."));
    assert!(!reply("p2", "a1", ""), "a few words");
    assert!(!reply("p3", "a1", "Fixed. "), "trimmed");
    assert!(!reply("p4", "a9", "Fixed."), "on an annotation");

    db.execute("DELETE FROM annotations WHERE id = 'a1'", [])
        .unwrap();
    assert_eq!(
        count(&db, "annotation_replies"),
        0,
        "an annotation goes with its replies"
    );
}

#[test]
fn keeps_a_repositorys_layers_in_order_until_the_repository_goes() {
    let db = with_jane_at_acme();
    add_repository(&db, "app", ("acme", "app"), "The app.", None);
    add_org(&db, "globex", "Globex").unwrap();
    // Adds to repository "app", as of `org`, the layer `name` at `position`, its id made of both
    // ("0 Schema"), so each try is a layer of its own.
    let layer =
        |org: &str, position: i64, name: &str, description: &str| {
            db.execute(
            "INSERT INTO repository_layers (id, org_id, repository_id, position, name, description)
             VALUES (?1, ?2, 'app', ?3, ?4, ?5)",
            params![format!("{position} {name}"), org, position, name, description],
        )
        };

    assert!(layer("acme", 0, "Schema", "SQL migrations").is_ok());
    let again = db.execute(
        "INSERT INTO repository_layers (id, org_id, repository_id, position, name, description)
         VALUES ('0 Schema', 'acme', 'app', 5, 'Docs', 'x')",
        [],
    );
    assert!(again.is_err(), "each id once");
    assert!(layer("acme", 1, "Models", &"é".repeat(300)).is_ok());
    assert!(layer("acme", 11, "UI", "React").is_ok(), "the 12th place");
    assert!(layer("acme", 12, "Docs", "x").is_err(), "at most 12");
    assert!(layer("acme", 0, "Docs", "x").is_err(), "one layer a place");
    assert!(
        layer("acme", 2, "schema", "x").is_err(),
        "one of each name, whatever its case"
    );
    assert!(
        layer("globex", 3, "Docs", "x").is_err(),
        "Acme's repository"
    );
    for (position, name, description) in [
        (3, "", "x"),
        (4, " Docs", "x"),
        (5, &"x".repeat(41) as &str, "x"),
        (6, "Do\ncs", "x"),
        (7, "other", "x"),
        (8, "Docs", ""),
        (9, "Docs", " x"),
        (10, "Docs", &"x".repeat(301)),
    ] {
        assert!(
            layer("acme", position, name, description).is_err(),
            "{name:?}"
        );
    }

    db.execute("DELETE FROM repositories WHERE id = 'app'", [])
        .unwrap();
    assert_eq!(count(&db, "repository_layers"), 0);
}

// --- paces ---------------------------------------------------------------------------------

#[test]
fn keeps_one_pace_an_account_whoever_sends_as_it_until_its_org_goes() {
    let db = with_jane_at_acme();
    let keep = |account: &str, stretch: i64| {
        db.execute(
            "INSERT INTO paces (org_id, account, stretch, ceiling, ceiling_set_at,
                                paused_until, strikes, clean, updated_at)
             VALUES ('acme', ?1, ?2, 16, 1, 5, 1, 0, 1)",
            params![account, stretch],
        )
    };

    keep("linkedin-jane", 200).unwrap();
    assert!(keep("linkedin-jane", 400).is_err(), "one an account");
    keep("linkedin-tom", 100).unwrap();

    db.execute("DELETE FROM members WHERE user_id = 'jane'", [])
        .unwrap();
    assert_eq!(count(&db, "paces"), 2, "an account's, as its sender leaves");
    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();
    assert_eq!(count(&db, "paces"), 0);
}

#[test]
fn moves_each_members_pace_to_their_identity_through_0059() {
    let db = empty();
    migrate(&db, |name| name < "0059");
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_user(&db, "omar", "omar@example.com").unwrap();
    add_user(&db, "sami", "sami@example.com").unwrap();
    add_org(&db, "acme", "Acme").unwrap();
    for member in ["jane", "omar", "sami"] {
        add_member(&db, "acme", member, "member").unwrap();
    }
    // Jane and Omar both chose Jane's account before accounts had owners; Sami chose none.
    let choose = |member: &str, platform: Option<&str>| {
        db.execute(
            "INSERT INTO member_settings (org_id, member_id, auto_react, auto_repost, scheduling,
                                          advanced, publora_platform, updated_at)
             VALUES ('acme', ?1, 0, 0, 1, 0, ?2, 5)",
            params![member, platform],
        )
        .unwrap();
    };
    choose("jane", Some("linkedin-jane"));
    choose("omar", Some("linkedin-jane"));
    choose("sami", None);
    let keep = |member: &str, stretch: i64| {
        db.execute(
            "INSERT INTO paces (org_id, member_id, stretch, ceiling, ceiling_set_at,
                                paused_until, strikes, clean, updated_at)
             VALUES ('acme', ?1, ?2, NULL, NULL, NULL, 0, 0, 1)",
            params![member, stretch],
        )
        .unwrap();
    };
    keep("jane", 200);
    keep("omar", 400);
    keep("sami", 800);

    migrate(&db, |name| name >= "0059");

    let stretches: Vec<(String, i64)> = db
        .prepare("SELECT account, stretch FROM paces ORDER BY account")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        stretches,
        [("linkedin-jane".to_string(), 400)],
        "the stricter of the two; none for an account nobody chose"
    );
}

// --- issues --------------------------------------------------------------------------------

/// Jane at Acme with issue `#1`, "a", in the backlog; and Globex, another org.
fn with_an_issue() -> Connection {
    let db = with_jane_at_acme();
    add_org(&db, "globex", "Globex").unwrap();
    add_issue(&db, "a", 1, "Draft the hiring post").unwrap();
    db
}

/// Adds Acme's issue `id`, numbered `number`, titled `title`, in the backlog with no priority.
fn add_issue(db: &Connection, id: &str, number: i64, title: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO issues (id, org_id, number, title, status, priority, created_by,
                             created_at, updated_at)
         VALUES (?1, 'acme', ?2, ?3, 'backlog', 'none', 'jane', 1, 1)",
        params![id, number, title],
    )
}

/// Whether issue "a" takes `value` (an SQL literal) in its column `column`.
fn takes(db: &Connection, column: &str, value: &str) -> bool {
    sets(db, &format!("{column} = {value}"))
}

/// Whether issue "a" takes the assignments `set`, together: "status = 'done', completed_at = 5".
fn sets(db: &Connection, set: &str) -> bool {
    db.execute(&format!("UPDATE issues SET {set} WHERE id = 'a'"), [])
        .is_ok()
}

#[test]
fn numbers_an_issue_once_per_org_and_titles_it_in_one_line() {
    let db = with_an_issue();

    assert!(add_issue(&db, "b", 1, "Another").is_err(), "#1 is a's");
    assert!(add_issue(&db, "c", 0, "Another").is_err(), "from 1");
    assert!(add_issue(&db, "d", 2, " Untrimmed").is_err());
    assert!(add_issue(&db, "e", 2, "").is_err());
    assert!(add_issue(&db, "f", 2, "Two\nlines").is_err());
    assert!(add_issue(&db, "g", 2, &"x".repeat(256)).is_err());
    assert!(add_issue(&db, "h", 2, &"x".repeat(255)).is_ok());
    assert!(takes(&db, "description", "'- why\n- how'"));
    assert!(takes(&db, "description", "NULL"), "none");
    assert!(!takes(&db, "description", "''"), "none is null");
    assert!(!takes(&db, "description", "' untrimmed'"));
}

#[test]
fn keeps_an_issue_to_a_status_and_priority_closing_it_with_a_time() {
    let db = with_an_issue();

    assert!(takes(&db, "status", "'in-progress'"));
    assert!(!takes(&db, "status", "'in_progress'"), "kebab-case");
    assert!(takes(&db, "priority", "'urgent'"));
    assert!(!takes(&db, "priority", "'p1'"));
    assert!(!takes(&db, "status", "'done'"), "done with no time");
    assert!(sets(&db, "status = 'done', completed_at = 5"));
    assert!(
        !sets(&db, "status = 'todo', completed_at = 5"),
        "open with a time"
    );
    assert!(sets(&db, "status = 'todo', completed_at = NULL"));
}

#[test]
fn takes_a_due_day_that_exists() {
    let db = with_an_issue();

    assert!(takes(&db, "due_on", "'2026-11-02'"));
    assert!(takes(&db, "due_on", "NULL"));
    assert!(!takes(&db, "due_on", "'2026-02-30'"), "no such day");
    assert!(!takes(&db, "due_on", "'2 Nov'"));
    assert!(
        !takes(&db, "due_on", "'2026-11-02 10:00'"),
        "a day, no hour"
    );
}

#[test]
fn assigns_an_issue_to_a_user_until_their_account_goes() {
    let db = with_an_issue();
    add_user(&db, "omar", "omar@example.com").unwrap();
    add_member(&db, "acme", "omar", "member").unwrap();

    assert!(!takes(&db, "assignee_id", "'nobody'"), "no such user");
    assert!(takes(&db, "assignee_id", "'omar'"));
    db.execute("DELETE FROM users WHERE id = 'omar'", [])
        .unwrap();
    let assignee: Option<String> = db
        .query_row("SELECT assignee_id FROM issues WHERE id = 'a'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(assignee, None);
}

#[test]
fn labels_an_issue_with_its_own_orgs_labels_once_and_drops_them_with_it() {
    let db = with_an_issue();
    let label = |id: &str, org: &str, name: &str| {
        db.execute(
            "INSERT INTO issue_labels (id, org_id, name, created_at, updated_at)
             VALUES (?1, ?2, ?3, 1, 1)",
            params![id, org, name],
        )
    };
    let link = |label: &str| {
        db.execute(
            "INSERT INTO issue_label_links (org_id, issue_id, label_id) VALUES ('acme', 'a', ?1)",
            [label],
        )
    };

    assert!(label("bug", "acme", "Bug").is_ok());
    assert!(label("bug2", "acme", "BUG").is_err(), "whatever its case");
    assert!(label("gbug", "globex", "Bug").is_ok(), "another org's");
    assert!(label("pad", "acme", " Design").is_err(), "untrimmed");
    assert!(label("long", "acme", &"x".repeat(41)).is_err());
    assert!(link("bug").is_ok());
    assert!(link("bug").is_err(), "once");
    assert!(link("gbug").is_err(), "Globex's label");

    db.execute("DELETE FROM issue_labels WHERE id = 'bug'", [])
        .unwrap();
    assert_eq!(
        count(&db, "issue_label_links"),
        0,
        "a removed label leaves the issue"
    );
    assert_eq!(count(&db, "issues"), 1);
    label("design", "acme", "Design").unwrap();
    link("design").unwrap();
    db.execute("DELETE FROM issues WHERE id = 'a'", []).unwrap();
    assert_eq!(count(&db, "issue_label_links"), 0);
}

#[test]
fn puts_an_issue_under_another_until_the_other_goes() {
    let db = with_an_issue();
    add_issue(&db, "b", 2, "Pick a picture").unwrap();
    let parent_of = |id: &str| -> Option<String> {
        db.query_row("SELECT parent_id FROM issues WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .unwrap()
    };

    assert!(!takes(&db, "parent_id", "'a'"), "not under itself");
    assert!(!takes(&db, "parent_id", "'nothing'"), "no such issue");
    db.execute("UPDATE issues SET parent_id = 'a' WHERE id = 'b'", [])
        .unwrap();
    assert_eq!(parent_of("b").as_deref(), Some("a"));

    db.execute("DELETE FROM issues WHERE id = 'a'", []).unwrap();
    assert_eq!(parent_of("b"), None, "a top-level issue now");
}

#[test]
fn keeps_a_comment_on_an_issue_of_its_own_org_until_the_issue_goes() {
    let db = with_an_issue();
    let comment = |id: &str, org: &str, body: &str, updated_at: i64| {
        db.execute(
            "INSERT INTO issue_comments (id, org_id, issue_id, created_by, body, created_at,
                                         updated_at)
             VALUES (?1, ?2, 'a', 'jane', ?3, 5, ?4)",
            params![id, org, body, updated_at],
        )
    };

    assert!(comment("c1", "acme", "Looks good\n\n- one thing", 5).is_ok());
    assert!(
        comment("c2", "globex", "Not theirs", 5).is_err(),
        "Globex's"
    );
    assert!(comment("c3", "acme", " untrimmed", 5).is_err());
    assert!(comment("c4", "acme", "", 5).is_err());
    assert!(comment("c5", "acme", &"x".repeat(10_001), 5).is_err());
    assert!(comment("c6", "acme", "Edited before written", 4).is_err());
    assert!(comment("c7", "acme", "Edited", 9).is_ok());

    db.execute("DELETE FROM issues WHERE id = 'a'", []).unwrap();
    assert_eq!(count(&db, "issue_comments"), 0);
}

#[test]
fn takes_replies_in_a_comments_thread_until_the_comment_goes() {
    let db = with_an_issue();
    let comment = |id: &str, parent: Option<&str>| {
        db.execute(
            "INSERT INTO issue_comments (id, org_id, issue_id, created_by, body, created_at,
                                         updated_at, parent_id)
             VALUES (?1, 'acme', 'a', 'jane', 'Looks good', 5, 5, ?2)",
            params![id, parent],
        )
    };

    assert!(comment("c1", None).is_ok(), "opens a thread");
    assert!(comment("c2", Some("c1")).is_ok(), "a reply");
    assert!(comment("c3", Some("c3")).is_err(), "not to itself");
    assert!(comment("c4", Some("nothing")).is_err(), "no such comment");

    db.execute("DELETE FROM issue_comments WHERE id = 'c1'", [])
        .unwrap();
    assert_eq!(count(&db, "issue_comments"), 0, "the thread goes whole");
}

#[test]
fn links_an_issue_to_its_orgs_pull_requests_until_either_end_goes() {
    let db = with_an_issue();
    add_repository(&db, "app", ("acme", "app"), "The app.", None);
    add_repository(&db, "www", ("acme", "www"), "The site.", None);
    db.execute(
        "INSERT INTO repositories (id, org_id, owner, name, description, created_by,
                                   created_at, updated_at)
         VALUES ('theirs', 'globex', 'globex', 'app', 'Theirs.', 'jane', 1, 1)",
        [],
    )
    .unwrap();
    // Links issue "a" (Acme's) to PR `number` of `repository`, as of `org`.
    let link = |org: &str, repository: &str, number: i64| {
        db.execute(
            "INSERT INTO issue_pulls (org_id, issue_id, repository_id, number, created_by,
                                      created_at)
             VALUES (?1, 'a', ?2, ?3, 'jane', 5)",
            params![org, repository, number],
        )
    };

    assert!(link("acme", "app", 118).is_ok());
    assert!(link("acme", "app", 119).is_ok(), "another PR of it");
    assert!(
        link("acme", "www", 118).is_ok(),
        "the same number elsewhere"
    );
    assert!(link("acme", "app", 118).is_err(), "each once");
    assert!(link("acme", "app", 0).is_err(), "numbers start at 1");
    assert!(link("acme", "theirs", 1).is_err(), "Globex's repository");
    assert!(link("globex", "theirs", 1).is_err(), "Acme's issue");
    assert!(link("acme", "nothing", 1).is_err(), "no such repository");

    db.execute("DELETE FROM repositories WHERE id = 'app'", [])
        .unwrap();
    assert_eq!(
        count(&db, "issue_pulls"),
        1,
        "a repository goes with its links"
    );
    assert_eq!(count(&db, "issues"), 1);
    db.execute("DELETE FROM issues WHERE id = 'a'", []).unwrap();
    assert_eq!(count(&db, "issue_pulls"), 0, "an issue goes with its links");
    assert_eq!(count(&db, "repositories"), 2);
}

/// Adds Acme's project `id`, named `name`, planned, with no priority.
fn add_project(db: &Connection, id: &str, name: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO projects (id, org_id, name, status, priority, created_by, created_at,
                               updated_at)
         VALUES (?1, 'acme', ?2, 'planned', 'none', 'jane', 1, 1)",
        params![id, name],
    )
}

/// Whether project "p" takes the assignments `set`, together: "start_on = '2026-11-02'".
fn project_takes(db: &Connection, set: &str) -> bool {
    db.execute(&format!("UPDATE projects SET {set} WHERE id = 'p'"), [])
        .is_ok()
}

#[test]
fn names_a_project_once_per_org_within_its_dates() {
    let db = with_an_issue();
    add_project(&db, "p", "Hiring series").unwrap();

    assert!(
        add_project(&db, "q", "hiring SERIES").is_err(),
        "whatever its case"
    );
    assert!(add_project(&db, "r", " Padded").is_err());
    assert!(add_project(&db, "s", &"x".repeat(81)).is_err());
    assert!(project_takes(&db, "status = 'in-progress'"));
    assert!(!project_takes(&db, "status = 'active'"));
    assert!(project_takes(&db, "summary = 'Five posts'"));
    assert!(!project_takes(&db, "summary = 'Two\nlines'"));
    assert!(project_takes(
        &db,
        "start_on = '2026-11-02', target_on = '2026-12-18'"
    ));
    assert!(
        !project_takes(&db, "target_on = '2026-11-01'"),
        "ends before it starts"
    );
    assert!(!project_takes(&db, "start_on = '2026-02-30'"));
}

#[test]
fn keeps_a_projects_issues_once_it_goes() {
    let db = with_an_issue();
    add_project(&db, "p", "Hiring series").unwrap();

    assert!(!takes(&db, "project_id", "'nothing'"), "no such project");
    assert!(takes(&db, "project_id", "'p'"));
    db.execute("DELETE FROM projects WHERE id = 'p'", [])
        .unwrap();
    let project: Option<String> = db
        .query_row("SELECT project_id FROM issues WHERE id = 'a'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(project, None);
    assert_eq!(count(&db, "issues"), 1);
}

#[test]
fn links_an_issue_to_its_own_orgs_ideas_once_until_either_goes() {
    let db = with_an_issue();
    db.execute_batch(
        "INSERT INTO idea_groups (id, org_id, name, position, created_at, updated_at)
         VALUES ('new', 'acme', 'New', 0, 1, 1), ('gnew', 'globex', 'New', 0, 1, 1);
         INSERT INTO ideas (id, org_id, group_id, position, created_by, body, created_at,
                            updated_at)
         VALUES ('d', 'acme', 'new', 0, 'jane', 'Why we hire slowly', 1, 1),
                ('e', 'acme', 'new', 1, 'jane', 'Our first customers', 1, 1),
                ('g', 'globex', 'gnew', 0, 'jane', 'Theirs', 1, 1);",
    )
    .unwrap();
    let link = |idea: &str| {
        db.execute(
            "INSERT INTO issue_ideas (org_id, issue_id, idea_id, created_at)
             VALUES ('acme', 'a', ?1, 1)",
            [idea],
        )
    };

    assert!(link("d").is_ok());
    assert!(link("d").is_err(), "once");
    assert!(link("g").is_err(), "Globex's idea");
    assert!(link("e").is_ok());

    db.execute("DELETE FROM ideas WHERE id = 'd'", []).unwrap();
    assert_eq!(count(&db, "issue_ideas"), 1, "the idea's link goes");
    assert_eq!(count(&db, "issues"), 1, "the issue stays");
    db.execute("DELETE FROM issues WHERE id = 'a'", []).unwrap();
    assert_eq!(count(&db, "issue_ideas"), 0);
    assert_eq!(count(&db, "ideas"), 2, "the ideas stay");
}

#[test]
fn removes_an_orgs_issues_labels_and_numbering_with_it() {
    let db = with_an_issue();
    db.execute_batch(
        "INSERT INTO issue_numbers (org_id, last) VALUES ('acme', 1), ('globex', 3);
         INSERT INTO issue_labels (id, org_id, name, created_at, updated_at)
         VALUES ('bug', 'acme', 'Bug', 1, 1), ('gbug', 'globex', 'Bug', 1, 1);
         INSERT INTO issue_label_links (org_id, issue_id, label_id) VALUES ('acme', 'a', 'bug');",
    )
    .unwrap();

    assert!(
        db.execute(
            "INSERT INTO issue_numbers (org_id, last) VALUES ('acme', 2)",
            []
        )
        .is_err(),
        "one counter an org"
    );
    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();
    assert_eq!(count(&db, "issues"), 0);
    assert_eq!(count(&db, "issue_label_links"), 0);
    assert_eq!(count(&db, "issue_labels"), 1, "Globex's stays");
    assert_eq!(count(&db, "issue_numbers"), 1);
}

// --- Companies (0052_companies.sql) ---------------------------------------------------------

const NEUODEV: &str = "https://www.linkedin.com/company/neuodev";

/// Adds `org`'s company `id` at the page `url`, added and assigned by jane.
fn add_company(db: &Connection, id: &str, org: &str, url: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO companies (id, org_id, linkedin_url, assignee_id, created_by, created_at,
                                updated_at)
         VALUES (?1, ?2, ?3, 'jane', 'jane', 1, 1)",
        params![id, org, url],
    )
}

/// Whether company "c" takes the assignments `set`, together: "name = 'Neuodev'".
fn company_takes(db: &Connection, set: &str) -> bool {
    db.execute(&format!("UPDATE companies SET {set} WHERE id = 'c'"), [])
        .is_ok()
}

/// Links `org`'s lead `lead` to its company `company`, as jane.
fn add_employee(db: &Connection, org: &str, company: &str, lead: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO employees (org_id, company_id, lead_id, created_by, created_at)
         VALUES (?1, ?2, ?3, 'jane', 1)",
        params![org, company, lead],
    )
}

#[test]
fn keeps_a_company_page_once_per_org_and_only_canonical() {
    let db = with_jane_at_acme();
    add_org(&db, "globex", "Globex").unwrap();

    assert!(add_company(&db, "c", "acme", NEUODEV).is_ok());
    assert!(add_company(&db, "d", "acme", NEUODEV).is_err());
    assert!(
        add_company(&db, "e", "globex", NEUODEV).is_ok(),
        "another org's"
    );
    for url in [
        "https://www.linkedin.com/company/",
        "linkedin.com/company/neuodev",
        JANE_DOE,
    ] {
        assert!(add_company(&db, url, "acme", url).is_err(), "{url}");
    }
}

#[test]
fn stores_what_harvestapi_told_never_blank() {
    let db = with_jane_at_acme();
    add_company(&db, "c", "acme", NEUODEV).unwrap();

    assert!(company_takes(
        &db,
        "linkedin_id = '76543210', name = 'Neuodev', industries = '[\"Software\"]',
         employee_count = 12, employee_range = '11-50', founded_year = 2019"
    ));
    assert!(
        !company_takes(&db, "linkedin_id = 'neuodev'"),
        "digits only"
    );
    assert!(!company_takes(&db, "linkedin_id = ''"));
    assert!(!company_takes(&db, "name = ' Neuodev'"), "untrimmed");
    for column in ["tagline", "website", "logo_url", "headquarters", "phone"] {
        assert!(!company_takes(&db, &format!("{column} = ''")), "{column}");
    }
    assert!(!company_takes(&db, "industries = 'Software'"), "not JSON");
    assert!(!company_takes(&db, "specialities = '{}'"), "not a list");
    assert!(!company_takes(&db, "employee_count = -1"));
    assert!(!company_takes(&db, "assignee_id = 'nobody'"));
    assert!(company_takes(&db, "assignee_id = NULL"));
}

#[test]
fn links_a_lead_to_its_own_orgs_company_once_until_either_goes() {
    let db = with_jane_at_acme();
    add_org(&db, "globex", "Globex").unwrap();
    add_company(&db, "c", "acme", NEUODEV).unwrap();
    add_company(&db, "g", "globex", NEUODEV).unwrap();
    add_lead(&db, "a", "acme", JANE_DOE).unwrap();
    add_lead(&db, "b", "acme", "https://www.linkedin.com/in/omar-k").unwrap();

    assert!(add_employee(&db, "acme", "c", "a").is_ok());
    assert!(add_employee(&db, "acme", "c", "a").is_err(), "once");
    assert!(
        add_employee(&db, "acme", "g", "a").is_err(),
        "another org's company"
    );
    assert!(
        add_employee(&db, "globex", "g", "a").is_err(),
        "another org's lead"
    );
    add_employee(&db, "acme", "c", "b").unwrap();

    db.execute("DELETE FROM leads WHERE id = 'a'", []).unwrap();
    assert_eq!(count(&db, "employees"), 1, "the lead's link goes with it");
    db.execute("DELETE FROM companies WHERE id = 'c'", [])
        .unwrap();
    assert_eq!(count(&db, "employees"), 0, "the company's links go with it");
}

// --- Lead and company tags (0053_tagging.sql) -----------------------------------------------

/// Adds `org`'s tag `id` to `table` (`lead_tags` or `company_tags`), named `name`, by jane.
fn add_subject_tag(
    db: &Connection,
    table: &str,
    org: &str,
    id: &str,
    name: &str,
) -> rusqlite::Result<usize> {
    db.execute(
        &format!(
            "INSERT INTO {table} (id, org_id, name, description, created_by, created_at,
                                  updated_at)
             VALUES (?1, ?2, ?3, 'What it means.', 'jane', 1, 1)"
        ),
        params![id, org, name],
    )
}

#[test]
fn names_a_lead_or_company_tag_once_per_org_and_set() {
    let db = with_jane_at_acme();
    add_org(&db, "globex", "Globex").unwrap();

    for table in ["lead_tags", "company_tags"] {
        let id = |suffix: &str| format!("{table}-{suffix}");
        assert!(add_subject_tag(&db, table, "acme", &id("a"), "Decision maker").is_ok());
        assert!(
            add_subject_tag(&db, table, "acme", &id("b"), "decision MAKER").is_err(),
            "{table}: whatever its case"
        );
        assert!(
            add_subject_tag(&db, table, "globex", &id("c"), "Decision maker").is_ok(),
            "{table}: another org's"
        );
        for name in ["", " Padded", &"x".repeat(41)] {
            assert!(
                add_subject_tag(&db, table, "acme", &id(name), name).is_err(),
                "{table}: {name:?}"
            );
        }
    }
}

#[test]
fn tags_a_lead_and_a_company_with_their_own_orgs_tags_until_either_goes() {
    let db = with_jane_at_acme();
    add_org(&db, "globex", "Globex").unwrap();
    add_lead(&db, "a", "acme", JANE_DOE).unwrap();
    add_company(&db, "c", "acme", NEUODEV).unwrap();
    add_subject_tag(&db, "lead_tags", "acme", "lt", "Decision maker").unwrap();
    add_subject_tag(&db, "lead_tags", "globex", "glt", "Decision maker").unwrap();
    add_subject_tag(&db, "company_tags", "acme", "ct", "Hiring").unwrap();
    let link = |table: &str, column: &str, org: &str, target: &str, tag: &str| {
        db.execute(
            &format!("INSERT INTO {table} (org_id, {column}, tag_id) VALUES (?1, ?2, ?3)"),
            params![org, target, tag],
        )
    };

    assert!(link("lead_tag_links", "lead_id", "acme", "a", "lt").is_ok());
    assert!(
        link("lead_tag_links", "lead_id", "acme", "a", "lt").is_err(),
        "once"
    );
    assert!(
        link("lead_tag_links", "lead_id", "acme", "a", "glt").is_err(),
        "another org's tag"
    );
    assert!(
        link("lead_tag_links", "lead_id", "acme", "a", "ct").is_err(),
        "a company's tag"
    );
    assert!(link("company_tag_links", "company_id", "acme", "c", "ct").is_ok());

    db.execute("DELETE FROM lead_tags WHERE id = 'lt'", [])
        .unwrap();
    assert_eq!(
        count(&db, "lead_tag_links"),
        0,
        "the tag's links go with it"
    );
    db.execute("DELETE FROM companies WHERE id = 'c'", [])
        .unwrap();
    assert_eq!(
        count(&db, "company_tag_links"),
        0,
        "the company's links go with it"
    );
}

// --- publora_keys ----------------------------------------------------------------------------

/// Keeps a Publora key of Acme's named `name`, brought by Jane, publishing or not.
fn add_key(db: &Connection, id: &str, name: &str, publishes: bool) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO publora_keys (id, org_id, name, sealed, hint, place, publishes, created_by,
                                   created_at, updated_at)
         VALUES (?1, 'acme', ?2, 'c2VhbGVk', '…1234', 'acme:publora-key:' || ?1, ?3, 'jane', 1, 1)",
        params![id, name, publishes],
    )
}

#[test]
fn moves_the_orgs_one_key_in_as_its_publishing_key_sealed_as_it_was() {
    let db = empty();
    migrate(&db, |name| name < "0055");
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_org(&db, "acme", "Acme").unwrap();
    add_member(&db, "acme", "jane", "admin").unwrap();
    set_secret(&db, "publora-key").unwrap();
    set_secret(&db, "github-token").unwrap();

    migrate(&db, |name| name >= "0055");

    let moved_key: (String, String, String, String, i64, String) = db
        .query_row(
            "SELECT id, name, sealed, place, publishes, created_by FROM publora_keys",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        )
        .unwrap();
    let (id, name, sealed, place, publishes, by) = moved_key;
    // A version 4 UUID: "0d6b0e8e-6b5a-4f6e-9a54-3c1f2d7e8b90".
    assert_eq!(id.len(), 36);
    assert_eq!(id.chars().nth(14), Some('4'));
    assert_eq!(name, "Publora");
    assert_eq!(sealed, "c2VhbGVk", "sealed as it was");
    assert_eq!(place, "acme:publora-key", "bound where it was");
    assert_eq!(publishes, 1);
    assert_eq!(by, "jane");
    assert_eq!(count(&db, "org_secrets"), 1, "the GitHub token stays");
}

#[test]
fn keeps_one_publishing_key_an_org() {
    let db = with_jane_at_acme();

    assert!(add_key(&db, "k1", "Acme", true).is_ok());
    assert!(
        add_key(&db, "k2", "Agency", true).is_err(),
        "one publishing key"
    );
    assert!(add_key(&db, "k2", "Agency", false).is_ok());
}

#[test]
fn names_a_key_once_per_org_whatever_its_case_and_goes_with_it() {
    let db = with_jane_at_acme();

    assert!(add_key(&db, "k1", "Agency", false).is_ok());
    assert!(add_key(&db, "k2", "AGENCY", false).is_err(), "once");
    assert!(
        add_key(&db, "k2", "Agency 2", false).is_ok(),
        "the same key, under another name"
    );

    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();
    assert_eq!(count(&db, "publora_keys"), 0);
}

// --- publora_accounts, key_accounts --------------------------------------------------------

/// Keeps Acme's account `id`, Publora's `platform_id`, seen at 1.
fn add_account(db: &Connection, id: &str, platform_id: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO publora_accounts (id, org_id, platform_id, platform, seen_at, created_at,
                                       updated_at)
         VALUES (?1, 'acme', ?2, 'linkedin', 1, 1, 1)",
        params![id, platform_id],
    )
}

/// Links key `key` to account `account`, as a sync saw it.
fn link_key(db: &Connection, key: &str, account: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO key_accounts (key_id, account_id) VALUES (?1, ?2)",
        params![key, account],
    )
}

#[test]
fn keeps_an_account_once_per_org_reached_by_many_keys_until_they_go() {
    let db = with_jane_at_acme();
    add_key(&db, "k1", "Acme", true).unwrap();
    add_key(&db, "k2", "Agency", false).unwrap();

    add_account(&db, "a1", "linkedin-jane").unwrap();
    assert!(
        add_account(&db, "a2", "linkedin-jane").is_err(),
        "once per org"
    );
    link_key(&db, "k1", "a1").unwrap();
    link_key(&db, "k2", "a1").unwrap();
    assert!(link_key(&db, "k2", "a1").is_err(), "a key reaches it once");
    assert!(link_key(&db, "k3", "a1").is_err(), "a key of the org's");

    db.execute("DELETE FROM publora_keys WHERE id = 'k2'", [])
        .unwrap();
    assert_eq!(
        count(&db, "key_accounts"),
        1,
        "the key's reach goes with it"
    );
    assert_eq!(count(&db, "publora_accounts"), 1, "the account stays");
    db.execute("DELETE FROM orgs WHERE id = 'acme'", [])
        .unwrap();
    assert_eq!(count(&db, "publora_accounts"), 0);
    assert_eq!(count(&db, "key_accounts"), 0);
}

#[test]
fn makes_each_members_linkedin_connection_their_own_account_through_0056() {
    let db = empty();
    migrate(&db, |name| name < "0056");
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_user(&db, "omar", "omar@example.com").unwrap();
    add_org(&db, "acme", "Acme").unwrap();
    add_member(&db, "acme", "jane", "admin").unwrap();
    add_member(&db, "acme", "omar", "member").unwrap();
    let choose = |member: &str, platform: &str| {
        db.execute(
            "INSERT INTO member_settings (org_id, member_id, auto_react, auto_repost, scheduling,
                                          advanced, publora_platform, updated_at)
             VALUES ('acme', ?1, 0, 0, 1, 0, ?2, 5)",
            params![member, platform],
        )
        .unwrap();
    };
    choose("jane", "linkedin-jane");
    choose("omar", "linkedin-acme");
    // The org's page, given to the org before; Omar had chosen it, wrongly.
    db.execute(
        "INSERT INTO channel_owners (org_id, channel, member_id, set_by, set_at)
         VALUES ('acme', 'linkedin-acme', NULL, 'jane', 1)",
        [],
    )
    .unwrap();

    migrate(&db, |name| name >= "0056");

    let owner_of = |channel: &str| -> Option<String> {
        db.query_row(
            "SELECT member_id FROM channel_owners WHERE org_id = 'acme' AND channel = ?1",
            [channel],
            |row| row.get(0),
        )
        .unwrap()
    };
    assert_eq!(owner_of("linkedin-jane"), Some("jane".to_string()), "hers");
    assert_eq!(owner_of("linkedin-acme"), None, "still the org's");
    assert_eq!(count(&db, "channel_owners"), 2);
}

// --- no advocacy (0067) --------------------------------------------------------------------

/// Every lead schedule's columns that 0067 keeps, by id.
const READ_SCHEDULES: &str = "SELECT id, org_id, member_id, proposal_id, part, reaction, text,
    due_at, status, engagement_id, error, attempts, account, created_at, updated_at
    FROM schedules ORDER BY id";

/// Every lead engagement's columns that 0067 keeps, by id.
const READ_ENGAGEMENTS: &str = "SELECT id, org_id, member_id, activity_id, part, reaction, text,
    linkedin_urn, source, made_at, undone_at, created_at FROM engagements ORDER BY id";

/// Every response, whole, by id.
const READ_RESPONSES: &str = "SELECT * FROM responses ORDER BY id";

/// Every row `sql` reads, each its columns' values in order: what a table holds, to compare
/// before and after a migration.
fn rows_of(db: &Connection, sql: &str) -> Vec<Vec<Value>> {
    let mut statement = db.prepare(sql).expect("the query prepares");
    let column_count = statement.column_count();
    statement
        .query_map([], |row| {
            (0..column_count)
                .map(|index| row.get(index))
                .collect::<rusqlite::Result<Vec<Value>>>()
        })
        .expect("the query runs")
        .collect::<rusqlite::Result<Vec<_>>>()
        .expect("each row reads")
}

/// One number `sql` answers: a count.
fn number_of(db: &Connection, sql: &str) -> i64 {
    db.query_row(sql, [], |row| row.get(0))
        .expect("the number reads")
}

#[test]
fn keeps_every_lead_schedule_engagement_and_response_through_0067() {
    let db = empty();
    migrate(&db, |name| name < "0067");
    // Jane's lead's post, her comment on it with a reply and a like in answer, the comment's
    // schedule done as it (sent as her account, after one try in passing), and a like waiting.
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_org(&db, "acme", "Acme").unwrap();
    add_member(&db, "acme", "jane", "admin").unwrap();
    add_lead(&db, "lead", "acme", JANE_DOE).unwrap();
    add_run(&db, "run", "acme", None).unwrap();
    add_scrape(&db, "scrape", "acme", "run", "lead").unwrap();
    add_activity(&db, "a", "post", "1", None).unwrap();
    add_proposal(&db, "p", "acme", "a").unwrap();
    add_engagement(&db, "comment", "jane", "comment", Some("Well said!")).unwrap();
    add_response(
        &db,
        "reply",
        "reply",
        "Omar K",
        Some("urn:li:comment:(activity:1,2)"),
    )
    .unwrap();
    add_response(&db, "liked", "reaction", "Sami R", None).unwrap();
    add_schedule(&db, "sent", "comment", "done").unwrap();
    add_schedule(&db, "waiting", "reaction", "scheduled").unwrap();
    db.execute(
        "UPDATE schedules SET engagement_id = 'comment', account = 'linkedin-jane', attempts = 1
         WHERE id = 'sent'",
        [],
    )
    .unwrap();
    // What the lead rows are before 0067, to find them as they were after it.
    let schedules = rows_of(&db, READ_SCHEDULES);
    let engagements = rows_of(&db, READ_ENGAGEMENTS);
    let responses = rows_of(&db, READ_RESPONSES);
    // Tom's account an advocate boosting publication `pub1`: a like waiting, a repost done as
    // its engagement with a like in answer, the boost chosen, a comment left out and one written.
    add_account(&db, "a1", "linkedin-tom").unwrap();
    db.execute_batch(
        "INSERT INTO advocates (id, org_id, account_id, created_by, updated_by, created_at,
                                updated_at)
         VALUES ('v1', 'acme', 'a1', 'jane', 'jane', 1, 1);
         INSERT INTO engagements (id, org_id, advocate_id, publication_id, channel, part,
                                  linkedin_urn, source, made_at, created_at)
         VALUES ('boosted', 'acme', 'v1', 'pub1', 'linkedin-acme', 'repost', 'urn:li:share:9',
                 'schedule', 1, 1);
         INSERT INTO responses (id, org_id, engagement_id, part, by_name, made_at, created_at)
         VALUES ('boost-liked', 'acme', 'boosted', 'reaction', 'Lina M', 1, 1);
         INSERT INTO schedules (id, org_id, advocate_id, publication_id, channel, part, reaction,
                                due_at, status, created_at, updated_at)
         VALUES ('boost-like', 'acme', 'v1', 'pub1', 'linkedin-acme', 'reaction', 'like', 5,
                 'scheduled', 1, 1);
         INSERT INTO schedules (id, org_id, advocate_id, publication_id, channel, part, due_at,
                                status, engagement_id, created_at, updated_at)
         VALUES ('boost-repost', 'acme', 'v1', 'pub1', 'linkedin-acme', 'repost', 5, 'done',
                 'boosted', 1, 1);
         INSERT INTO boosts (org_id, publication_id, boosted, updated_by, updated_at)
         VALUES ('acme', 'pub1', 1, 'jane', 1);
         INSERT INTO boost_skips (org_id, publication_id, advocate_id, part, created_by,
                                  created_at)
         VALUES ('acme', 'pub1', 'v1', 'comment', 'jane', 1);
         INSERT INTO boost_comments (id, org_id, publication_id, channel, advocate_id, text,
                                     post_text, created_at, updated_at)
         VALUES ('c1', 'acme', 'pub1', 'linkedin-acme', 'v1', 'Proud of the team.',
                 'We shipped it.', 1, 1);",
    )
    .unwrap();

    migrate(&db, |name| name >= "0067");

    assert_eq!(
        rows_of(&db, READ_SCHEDULES),
        schedules,
        "every lead schedule"
    );
    assert_eq!(
        rows_of(&db, READ_ENGAGEMENTS),
        engagements,
        "every lead engagement"
    );
    assert_eq!(
        rows_of(&db, READ_RESPONSES),
        responses,
        "every response to one, alone"
    );
    // Neither the advocates' tables nor their columns are left.
    assert_eq!(
        number_of(
            &db,
            "SELECT count(*) FROM sqlite_master
             WHERE name IN ('advocates', 'boosts', 'boost_skips', 'boost_comments')"
        ),
        0,
        "the tables"
    );
    assert_eq!(
        number_of(
            &db,
            "SELECT count(*) FROM pragma_table_info('schedules')
             WHERE name IN ('advocate_id', 'publication_id', 'channel')"
        ) + number_of(
            &db,
            "SELECT count(*) FROM pragma_table_info('engagements')
             WHERE name IN ('advocate_id', 'publication_id', 'channel')"
        ),
        0,
        "the columns"
    );
    // A part with no member, and an engagement on no activity, are refused again.
    assert!(
        db.execute(
            "INSERT INTO schedules (id, org_id, proposal_id, part, reaction, due_at, status,
                                    created_at, updated_at)
             VALUES ('nobody', 'acme', 'p', 'reaction', 'like', 5, 'cancelled', 1, 1)",
            [],
        )
        .is_err(),
        "a part with no member"
    );
    assert!(
        db.execute(
            "INSERT INTO engagements (id, org_id, member_id, part, source, made_at, created_at)
             VALUES ('nowhere', 'acme', 'jane', 'repost', 'manual', 1, 1)",
            [],
        )
        .is_err(),
        "an engagement on no activity"
    );
    // The keys hold on the tables made anew: everything goes with the activity.
    db.execute("DELETE FROM activities WHERE id = 'a'", [])
        .unwrap();
    for table in ["schedules", "engagements", "responses"] {
        assert_eq!(count(&db, table), 0, "{table}");
    }
}

// --- visits (docs/visits.md, 0068) ------------------------------------------------------------

/// Records a visit by `member` in acme, a profile's when `lead` is given.
fn add_visit(
    db: &Connection,
    id: &str,
    member: &str,
    lead: Option<&str>,
) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO visits (id, org_id, member_id, source, origin, kind, url, lead_id,
                             visited_at, created_at)
         VALUES (?1, 'acme', ?2, 'xsocial', 'window', 'profile',
                 'https://www.linkedin.com/in/jane-doe', ?3, 1, 1)",
        params![id, member, lead],
    )
}

// 0068 rebuilds `member_settings` without its CHECKs. Every member's settings come through as
// they were, with no LinkedIn plan picked yet.
#[test]
fn keeps_every_members_settings_through_0068() {
    let db = empty();
    migrate(&db, |name| name < "0068");
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_org(&db, "acme", "Acme").unwrap();
    add_member(&db, "acme", "jane", "admin").unwrap();
    db.execute(
        "INSERT INTO member_settings (org_id, member_id, model, effort, daily_limit, auto_react,
                                      auto_repost, scheduling, advanced, publora_platform,
                                      time_zone, folders, updated_at)
         VALUES ('acme', 'jane', 'claude-opus-5-5', 'max', 3, 1, 0, 1, 0, 'linkedin-jane',
                 'Africa/Cairo', '[\"/Users/jane/Notes\"]', 7)",
        [],
    )
    .unwrap();

    migrate(&db, |name| name >= "0068");

    let kept_settings = rows_of(
        &db,
        "SELECT model, effort, daily_limit, auto_react, auto_repost, scheduling, advanced,
                publora_platform, time_zone, folders, linkedin_plan, updated_at
         FROM member_settings",
    );
    let text = |value: &str| Value::Text(value.to_string());
    assert_eq!(
        kept_settings,
        [vec![
            text("claude-opus-5-5"),
            text("max"),
            Value::Integer(3),
            Value::Integer(1),
            Value::Integer(0),
            Value::Integer(1),
            Value::Integer(0),
            text("linkedin-jane"),
            text("Africa/Cairo"),
            text("[\"/Users/jane/Notes\"]"),
            Value::Null,
            Value::Integer(7),
        ]]
    );
    // What the old CHECKs refused is the code's to refuse now: a daily limit of 99 is stored.
    assert!(
        db.execute(
            "UPDATE member_settings SET daily_limit = 99, linkedin_plan = 'premium'",
            [],
        )
        .is_ok()
    );
}

// A visit is saved once by its id for each member, only for a member of the org, and goes when
// the member leaves. Another member's visit with the same id is theirs. Deleting a lead keeps
// their visits, which still count, without the lead.
#[test]
fn keeps_a_visit_once_for_a_member_until_they_leave() {
    let db = with_jane_at_acme();
    add_lead(&db, "lead", "acme", JANE_DOE).unwrap();

    assert!(add_visit(&db, "v1", "jane", Some("lead")).is_ok());
    assert!(
        add_visit(&db, "v1", "jane", None).is_err(),
        "the same visit twice"
    );
    assert!(
        add_visit(&db, "v2", "omar", None).is_err(),
        "omar is no member"
    );
    assert!(
        add_visit(&db, "v3", "jane", Some("nobody")).is_err(),
        "no such lead"
    );
    add_user(&db, "omar", "omar@example.com").unwrap();
    add_member(&db, "acme", "omar", "member").unwrap();
    assert!(
        add_visit(&db, "v1", "omar", None).is_ok(),
        "omar's visit with jane's id"
    );
    db.execute("DELETE FROM visits WHERE member_id = 'omar'", [])
        .unwrap();

    db.execute("DELETE FROM leads WHERE id = 'lead'", [])
        .unwrap();
    assert_eq!(count(&db, "visits"), 1, "the visit stays");
    assert_eq!(
        rows_of(&db, "SELECT lead_id FROM visits"),
        [vec![Value::Null]]
    );

    db.execute("DELETE FROM members WHERE user_id = 'jane'", [])
        .unwrap();
    assert_eq!(count(&db, "visits"), 0, "gone with jane's membership");
}

// --- conversations (docs/chat.md, 0069) --------------------------------------------------------

/// Adds to `org` the channel `id` named `name`, made by jane.
fn add_channel(db: &Connection, org: &str, id: &str, name: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO conversations (id, org_id, kind, name, topic, access, direct_key,
                                    created_by, created_at, updated_at, archived_at)
         VALUES (?1, ?2, 'channel', ?3, NULL, 'public', NULL, 'jane', 1, 1, NULL)",
        params![id, org, name],
    )
}

/// Adds to acme the DM `id` of the members' key `key`, opened by jane.
fn add_direct(db: &Connection, id: &str, key: &str) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO conversations (id, org_id, kind, name, topic, access, direct_key,
                                    created_by, created_at, updated_at, archived_at)
         VALUES (?1, 'acme', 'direct', NULL, NULL, NULL, ?2, 'jane', 1, 1, NULL)",
        params![id, key],
    )
}

/// Adds `member` of acme to acme's conversation `conversation`.
fn add_conversation_member(
    db: &Connection,
    conversation: &str,
    member: &str,
) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO conversation_members (org_id, conversation_id, member_id, joined_at)
         VALUES ('acme', ?1, ?2, 1)",
        params![conversation, member],
    )
}

// 0069 makes `#general` for every org there is, public, by its earliest admin, as the org was
// made, with every member in it, joined as they joined the org; each with an id of its own, laid
// out as a version 4 UUID.
#[test]
fn makes_general_for_every_org_with_every_member_through_0069() {
    let db = empty();
    migrate(&db, |name| name < "0069");
    add_user(&db, "jane", "jane@example.com").unwrap();
    add_user(&db, "omar", "omar@example.com").unwrap();
    add_org(&db, "acme", "Acme").unwrap();
    add_org(&db, "globex", "Globex").unwrap();
    add_member(&db, "acme", "jane", "admin").unwrap();
    add_member(&db, "acme", "omar", "member").unwrap();
    add_member(&db, "globex", "omar", "admin").unwrap();

    migrate(&db, |name| name >= "0069");

    let text = |value: &str| Value::Text(value.to_string());
    assert_eq!(
        rows_of(
            &db,
            "SELECT org_id, kind, name, access, created_by, created_at FROM conversations
             ORDER BY org_id"
        ),
        [
            vec![
                text("acme"),
                text("channel"),
                text("general"),
                text("public"),
                text("jane"),
                Value::Integer(1),
            ],
            vec![
                text("globex"),
                text("channel"),
                text("general"),
                text("public"),
                text("omar"),
                Value::Integer(1),
            ],
        ]
    );
    assert_eq!(
        rows_of(
            &db,
            "SELECT org_id, member_id FROM conversation_members ORDER BY org_id, member_id"
        ),
        [
            vec![text("acme"), text("jane")],
            vec![text("acme"), text("omar")],
            vec![text("globex"), text("omar")],
        ]
    );
    let general_ids: Vec<String> = db
        .prepare("SELECT id FROM conversations")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    for general_id in &general_ids {
        let characters: Vec<char> = general_id.chars().collect();
        assert_eq!(characters.len(), 36, "{general_id}");
        assert_eq!(characters.get(14), Some(&'4'), "{general_id}: version 4");
        assert!(
            characters
                .get(19)
                .is_some_and(|variant| "89ab".contains(*variant)),
            "{general_id}: its variant"
        );
    }
    assert_ne!(general_ids.first(), general_ids.last(), "an id of its own");
}

// A channel's name is its org's once, a DM's members' key too; only the org's members are in
// its conversations, and they leave them all as they leave the org. A conversation deleted takes
// its members with it.
#[test]
fn keeps_names_and_keys_once_and_members_within_the_org() {
    let db = with_jane_at_acme();
    add_org(&db, "globex", "Globex").unwrap();
    add_member(&db, "globex", "jane", "admin").unwrap();
    add_user(&db, "omar", "omar@example.com").unwrap();
    add_member(&db, "acme", "omar", "member").unwrap();

    assert!(add_channel(&db, "acme", "c1", "sales").is_ok());
    assert!(
        add_channel(&db, "acme", "c2", "sales").is_err(),
        "the same name twice in acme"
    );
    assert!(
        add_channel(&db, "globex", "c3", "sales").is_ok(),
        "the same name in another org"
    );
    assert!(add_direct(&db, "d1", "jane,omar").is_ok());
    assert!(
        add_direct(&db, "d2", "jane,omar").is_err(),
        "the same members' DM twice"
    );

    assert!(add_conversation_member(&db, "c1", "jane").is_ok());
    assert!(add_conversation_member(&db, "c1", "omar").is_ok());
    assert!(add_conversation_member(&db, "d1", "omar").is_ok());
    assert!(
        add_conversation_member(&db, "c1", "jane").is_err(),
        "jane in #sales twice"
    );
    assert!(
        add_conversation_member(&db, "c3", "jane").is_err(),
        "globex's channel, as acme's"
    );
    add_user(&db, "sara", "sara@example.com").unwrap();
    assert!(
        add_conversation_member(&db, "c1", "sara").is_err(),
        "sara is no member of acme"
    );

    db.execute("DELETE FROM members WHERE user_id = 'omar'", [])
        .unwrap();
    assert_eq!(
        count(&db, "conversation_members"),
        1,
        "omar left #sales and the DM with acme"
    );
    db.execute("DELETE FROM conversations WHERE id = 'c1'", [])
        .unwrap();
    assert_eq!(
        count(&db, "conversation_members"),
        0,
        "#sales gone with its members"
    );
}

// --- conversation messages (docs/chat.md, 0070) ------------------------------------------------

/// Writes jane's message `id` in acme's conversation `conversation`, a reply when `thread` names
/// its root.
fn add_message(
    db: &Connection,
    id: &str,
    conversation: &str,
    thread: Option<&str>,
) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO conversation_messages (id, org_id, conversation_id, author_id, thread_id,
             text, also_in_conversation, reply_count, replied_at, repliers, created_at,
             edited_at, deleted_at)
         VALUES (?1, 'acme', ?2, 'jane', ?3, 'Hi', 0, 0, NULL, '[]', 1, NULL, NULL)",
        params![id, conversation, thread],
    )
}

// A message is written only in a conversation of its org; a reply goes with its root, and every
// message with its conversation. A member's read mark starts empty.
#[test]
fn keeps_messages_with_their_conversation_and_replies_with_their_root() {
    let db = with_jane_at_acme();
    add_channel(&db, "acme", "c1", "sales").unwrap();
    add_conversation_member(&db, "c1", "jane").unwrap();

    assert!(add_message(&db, "m1", "c1", None).is_ok());
    assert!(add_message(&db, "m2", "c1", Some("m1")).is_ok());
    assert!(add_message(&db, "m3", "c1", Some("m1")).is_ok());
    assert!(
        add_message(&db, "m4", "nowhere", None).is_err(),
        "no such conversation"
    );
    assert!(
        add_message(&db, "m5", "c1", Some("nothing")).is_err(),
        "no such root"
    );
    assert_eq!(
        rows_of(
            &db,
            "SELECT read_up_to, read_up_to_at FROM conversation_members"
        ),
        [vec![Value::Null, Value::Null]]
    );

    db.execute("DELETE FROM conversation_messages WHERE id = 'm1'", [])
        .unwrap();
    assert_eq!(
        count(&db, "conversation_messages"),
        0,
        "the replies with their root"
    );
    add_message(&db, "m6", "c1", None).unwrap();
    db.execute("DELETE FROM conversations WHERE id = 'c1'", [])
        .unwrap();
    assert_eq!(
        count(&db, "conversation_messages"),
        0,
        "the messages with their conversation"
    );
}

// --- reactions, files, mentions, thread followers (docs/chat.md, 0071) -------------------------

// A reaction is a member's once per emoji; a message deleted takes its reactions, files,
// mentions and followers with it; a follower leaving the org stops following.
#[test]
fn keeps_what_a_message_carries_with_it() {
    let db = with_jane_at_acme();
    add_channel(&db, "acme", "c1", "sales").unwrap();
    add_message(&db, "m1", "c1", None).unwrap();
    let react = |emoji: &str| {
        db.execute(
            "INSERT INTO conversation_reactions (org_id, message_id, member_id, emoji, created_at)
             VALUES ('acme', 'm1', 'jane', ?1, 1)",
            params![emoji],
        )
    };
    assert!(react("👍").is_ok());
    assert!(react("👍").is_err(), "the same emoji twice");
    assert!(react("🎉").is_ok());
    db.execute(
        "INSERT INTO conversation_files (id, org_id, conversation_id, message_id, uploaded_by,
                                         name, media_type, size, created_at)
         VALUES ('f1', 'acme', 'c1', 'm1', 'jane', 'plan.pdf', 'application/pdf', 13, 1)",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO conversation_mentions (org_id, message_id, member_id)
         VALUES ('acme', 'm1', 'jane')",
        [],
    )
    .unwrap();
    let follow = |member: &str| {
        db.execute(
            "INSERT INTO thread_followers (org_id, root_id, member_id, read_up_to, read_up_to_at)
             VALUES ('acme', 'm1', ?1, NULL, NULL)",
            params![member],
        )
    };
    assert!(follow("jane").is_ok());
    assert!(follow("sara").is_err(), "sara is no member of acme");

    db.execute("DELETE FROM conversation_messages WHERE id = 'm1'", [])
        .unwrap();
    for table in [
        "conversation_reactions",
        "conversation_files",
        "conversation_mentions",
        "thread_followers",
    ] {
        assert_eq!(count(&db, table), 0, "{table} with its message");
    }
}
