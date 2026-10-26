//! What changes in the rows exported, so the data committed holds nothing that works anywhere
//! but in a dev app, and nothing that only meant something on someone's computer:
//!
//! | table             | column                        | becomes                                    |
//! | ----------------- | ----------------------------- | ------------------------------------------ |
//! | `users`           | `email`                       | `member1@xhire.dev`, by the order they joined |
//! | `users`           | `password`                    | the dev password's hash ([`DEV_PASSWORD`]) |
//! | `chats`           | `session_id`, `session_device`| null: a Claude Code session of their device |
//! | `messages`        | `tool_output`                 | its first [`TOOL_OUTPUT_CHARS`] characters, then "…" |
//! | `messages`        | `tool_output` of Claude Code's own tools ([`FILE_TOOLS`]) | null: what it read of the member's files |
//! | `member_settings` | `folders`                     | null: paths on their computer              |
//! | `org_settings`    | `mock_publora`                | 1: the dev API's pretend Publora, as the org's key isn't kept |
//! | `refs`            | `activity_id`, `asset_id`     | null when the activity isn't kept; null: no asset is |
//! | any               | any text naming a member's email | their dev email in its place: "write to me@acme.com" → "write to member1@xhire.dev" |
//! | any               | any path in a home folder     | "you" as its owner: "/Users/jane/Notes" → "/Users/you/Notes" |
//!
//! Every other value is kept as the API had it.

use std::collections::HashSet;

use serde_json::{Map, Value};

/// A row as wrangler answers it and the data files keep it: its columns by name.
pub type Row = Map<String, Value>;

/// The password every exported account signs in with, in the dev app only.
pub const DEV_PASSWORD: &str = "xsocial-dev-password";

/// [`DEV_PASSWORD`]'s Argon2id hash, as the API keeps a password (api/src/password.rs: 4 MiB, 1
/// pass, 1 lane), salted with "xsocial-dev-salt".
pub const DEV_PASSWORD_HASH: &str = "$argon2id$v=19$m=4096,t=1,p=1$eHNvY2lhbC1kZXYtc2FsdA$GUKbNyFPRfIS/CfEVI82wrRp0YgeszJ2EkZY5QA0D1s";

/// How much of a tool call's output a message keeps: enough to show what it returned.
pub const TOOL_OUTPUT_CHARS: usize = 2_000;

/// What scrubbing a table needs of the rest: the org's name, which the members' emails are made
/// of; the ids of the activities kept, which a ref may only point to; and each member's email
/// with their dev one, to replace wherever a text names it.
pub struct Context<'a> {
    pub org: &'a str,
    pub activities: &'a HashSet<String>,
    /// `("jane@acme.com", "member1@xhire.dev")`, …: the users' as [`emails`] pairs them.
    pub emails: &'a [(String, String)],
}

/// The `index`th member's dev email (from 0), in the org named `org`: (0, "Xhire") →
/// "member1@xhire.dev".
fn dev_email(org: &str, index: usize) -> String {
    format!("member{}@{}.dev", index + 1, slug(org))
}

/// Each of the `users`' email, as the API had it, with their dev email, in their order: what
/// [`Context::emails`] holds once the users are read.
pub fn emails(org: &str, users: &[Row]) -> Vec<(String, String)> {
    users
        .iter()
        .enumerate()
        .filter_map(|(index, user)| {
            let email = user.get("email").and_then(Value::as_str)?;
            Some((email.to_string(), dev_email(org, index)))
        })
        .collect()
}

/// `rows` of `table` scrubbed, as the table at the top says, in their order.
pub fn scrub(table: &str, rows: Vec<Row>, context: &Context) -> Vec<Row> {
    rows.into_iter()
        .enumerate()
        .map(|(index, mut row)| {
            match table {
                "users" => {
                    let email = dev_email(context.org, index);
                    row.insert("email".to_string(), Value::String(email));
                    row.insert(
                        "password".to_string(),
                        Value::String(DEV_PASSWORD_HASH.to_string()),
                    );
                }
                "chats" => {
                    row.insert("session_id".to_string(), Value::Null);
                    row.insert("session_device".to_string(), Value::Null);
                }
                "messages" => {
                    clip(&mut row, "tool_output", TOOL_OUTPUT_CHARS);
                    forget_file_reads(&mut row);
                }
                "member_settings" => {
                    row.insert("folders".to_string(), Value::Null);
                }
                "org_settings" => {
                    row.insert("mock_publora".to_string(), Value::from(1));
                }
                "refs" => {
                    let kept = row
                        .get("activity_id")
                        .and_then(Value::as_str)
                        .is_some_and(|id| context.activities.contains(id));
                    if !kept {
                        row.insert("activity_id".to_string(), Value::Null);
                    }
                    row.insert("asset_id".to_string(), Value::Null);
                }
                _ => {}
            }
            unname_members(&mut row, context.emails);
            row
        })
        .collect()
}

/// Puts each member's dev email in place of their own, and "you" in place of their home folder's
/// name, in every text of `row`: a chat message "Sign me in as me@acme.com" → "Sign me in as
/// member1@xhire.dev"; a tool's "/Users/jane/Notes/bio.md" → "/Users/you/Notes/bio.md".
fn unname_members(row: &mut Row, emails: &[(String, String)]) {
    for value in row.values_mut() {
        let Value::String(text) = value else {
            continue;
        };
        for (email, dev) in emails {
            if text.contains(email.as_str()) {
                *text = text.replace(email.as_str(), dev);
            }
        }
        if HOMES.iter().any(|(marker, _)| text.contains(marker)) {
            *text = unhome(text);
        }
    }
}

/// How a home folder is written in a path, and what ends its owner's name: macOS's and Linux's
/// folders, and Claude Code's name for a project in one, its slashes as hyphens
/// ("/Users/jane/Library" → "-Users-jane-Library").
const HOMES: [(&str, &[char]); 3] = [
    ("/Users/", &['/', '"', '\\', ' ', '\n']),
    ("/home/", &['/', '"', '\\', ' ', '\n']),
    ("-Users-", &['-', '/', '"', '\\', ' ', '\n']),
];

/// `text` with every home folder's owner named "you", as [`HOMES`] finds them.
///
/// | text                                              | result                                        |
/// | ------------------------------------------------- | --------------------------------------------- |
/// | `/Users/jane/Notes/bio.md`                        | `/Users/you/Notes/bio.md`                     |
/// | `saved to /home/omar/x and /Users/jane`           | `saved to /home/you/x and /Users/you`         |
/// | `.claude/projects/-Users-jane-Library-App/1.txt`  | `.claude/projects/-Users-you-Library-App/1.txt` |
/// | `nothing here`                                    | `nothing here`                                |
fn unhome(text: &str) -> String {
    HOMES.iter().fold(text.to_string(), |text, (marker, ends)| {
        rename_owners(&text, marker, ends)
    })
}

/// `text` with the name after each `marker`, up to one of `ends` (or the end), as "you".
fn rename_owners(text: &str, marker: &str, ends: &[char]) -> String {
    let mut renamed = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(marker) {
        let (before, from) = rest.split_at(at + marker.len());
        let name_length = from.find(ends).unwrap_or(from.len());
        renamed.push_str(before);
        renamed.push_str(HOME_OWNER);
        rest = &from[name_length..];
    }
    renamed.push_str(rest);
    renamed
}

/// Who a home folder belongs to, once scrubbed.
const HOME_OWNER: &str = "you";

/// An org's name as an email's domain is made of: its letters and digits, lower-cased.
/// "Xhire" → "xhire"; "H.Ib" → "hib"; "Acme Labs 2" → "acmelabs2".
fn slug(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

/// Claude Code's own tools, which the agent reads the member's files with (their notes, their
/// bio): a tool message by one of these names keeps its call, not what it read. The app's own
/// tools are named in lower case ("list_leads").
pub const FILE_TOOLS: [&str; 4] = ["Read", "Grep", "Glob", "Bash"];

/// Forgets what a tool message of [`FILE_TOOLS`] returned, its call kept: `{ "role": "tool",
/// "text": "Read", "tool_output": "# Jane\n…" }` → `"tool_output": null`.
fn forget_file_reads(row: &mut Row) {
    let reads_files = row.get("role").and_then(Value::as_str) == Some("tool")
        && row
            .get("text")
            .and_then(Value::as_str)
            .is_some_and(|name| FILE_TOOLS.contains(&name));
    if reads_files {
        row.insert("tool_output".to_string(), Value::Null);
    }
}

/// Cuts `row`'s text `column` to its first `limit` characters and "…", when it is longer; any
/// other value stays. 2,500 characters with a limit of 2,000 → 2,000 and "…".
fn clip(row: &mut Row, column: &str, limit: usize) {
    let Some(Value::String(text)) = row.get(column) else {
        return;
    };
    let Some((end, _)) = text.char_indices().nth(limit) else {
        return;
    };
    let clipped = format!("{}…", &text[..end]);
    row.insert(column.to_string(), Value::String(clipped));
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn row(value: Value) -> Row {
        value.as_object().cloned().unwrap()
    }

    fn scrubbed(table: &str, rows: Vec<Value>, activities: &[&str]) -> Vec<Value> {
        let activities: HashSet<String> = activities.iter().map(|id| id.to_string()).collect();
        let emails = [("jane@acme.com".to_string(), "member1@xhire.dev".to_string())];
        let context = Context {
            org: "Xhire",
            activities: &activities,
            emails: &emails,
        };
        let rows = rows.into_iter().map(row).collect();
        scrub(table, rows, &context)
            .into_iter()
            .map(Value::Object)
            .collect()
    }

    #[test]
    fn gives_each_member_a_dev_email_and_the_dev_password() {
        let users = scrubbed(
            "users",
            vec![
                json!({ "id": "u1", "email": "jane@acme.com", "password": "$argon2id$real" }),
                json!({ "id": "u2", "email": "omar@acme.com", "password": "$argon2id$real" }),
            ],
            &[],
        );

        assert_eq!(users[0]["email"], "member1@xhire.dev");
        assert_eq!(users[1]["email"], "member2@xhire.dev");
        assert_eq!(users[1]["password"], DEV_PASSWORD_HASH);
        assert_eq!(users[1]["id"], "u2", "the rest as it was");
    }

    #[test]
    fn forgets_what_only_meant_something_on_a_members_computer() {
        let chats = scrubbed(
            "chats",
            vec![json!({ "id": "c1", "session_id": "s", "session_device": "d", "title": "Hi" })],
            &[],
        );
        let settings = scrubbed(
            "member_settings",
            vec![json!({ "folders": "[\"/Users/jane/Notes\"]", "model": "claude-opus-5-5" })],
            &[],
        );

        assert_eq!(chats[0]["session_id"], Value::Null);
        assert_eq!(chats[0]["session_device"], Value::Null);
        assert_eq!(chats[0]["title"], "Hi");
        assert_eq!(settings[0]["folders"], Value::Null);
        assert_eq!(settings[0]["model"], "claude-opus-5-5");
    }

    #[test]
    fn clips_a_long_tool_output_by_characters() {
        let messages = scrubbed(
            "messages",
            vec![
                json!({ "tool_output": "é".repeat(TOOL_OUTPUT_CHARS + 500) }),
                json!({ "tool_output": "short" }),
                json!({ "tool_output": null }),
            ],
            &[],
        );

        let clipped = messages[0]["tool_output"].as_str().unwrap();
        assert_eq!(clipped.chars().count(), TOOL_OUTPUT_CHARS + 1);
        assert!(clipped.ends_with('…'));
        assert_eq!(messages[1]["tool_output"], "short");
        assert_eq!(messages[2]["tool_output"], Value::Null);
    }

    #[test]
    fn points_a_ref_only_at_a_kept_activity_and_no_asset() {
        let refs = scrubbed(
            "refs",
            vec![
                json!({ "id": "r1", "activity_id": "a1", "asset_id": "f1" }),
                json!({ "id": "r2", "activity_id": "gone", "asset_id": null }),
            ],
            &["a1"],
        );

        assert_eq!(refs[0]["activity_id"], "a1");
        assert_eq!(refs[0]["asset_id"], Value::Null);
        assert_eq!(refs[1]["activity_id"], Value::Null);
    }

    #[test]
    fn pairs_each_members_email_with_their_dev_one_in_their_order() {
        let users: Vec<Row> = [
            json!({ "email": "jane@acme.com" }),
            json!({ "email": "omar@acme.com" }),
        ]
        .into_iter()
        .map(row)
        .collect();

        assert_eq!(
            emails("Xhire", &users),
            [
                ("jane@acme.com".to_string(), "member1@xhire.dev".to_string()),
                ("omar@acme.com".to_string(), "member2@xhire.dev".to_string()),
            ]
        );
    }

    #[test]
    fn names_a_member_by_their_dev_email_in_any_text() {
        let messages = scrubbed(
            "messages",
            vec![
                json!({ "text": "Invite jane@acme.com and jane@acme.com again", "tokens_after": 3 }),
            ],
            &[],
        );

        assert_eq!(
            messages[0]["text"],
            "Invite member1@xhire.dev and member1@xhire.dev again"
        );
        assert_eq!(messages[0]["tokens_after"], 3);
    }

    #[test]
    fn keeps_the_call_not_what_it_read_of_a_members_files() {
        let messages = scrubbed(
            "messages",
            vec![
                json!({ "role": "tool", "text": "Read", "tool_output": "# Jane, bio" }),
                json!({ "role": "tool", "text": "list_leads", "tool_output": "{\"leads\":[]}" }),
            ],
            &[],
        );

        assert_eq!(messages[0]["text"], "Read");
        assert_eq!(messages[0]["tool_output"], Value::Null);
        assert_eq!(messages[1]["tool_output"], "{\"leads\":[]}");
    }

    #[test]
    fn names_no_home_folders_owner() {
        assert_eq!(
            unhome("/Users/jane/Notes/bio.md"),
            "/Users/you/Notes/bio.md"
        );
        assert_eq!(
            unhome("saved to /home/omar/x and /Users/jane"),
            "saved to /home/you/x and /Users/you"
        );
        assert_eq!(
            unhome(".claude/projects/-Users-jane-Library-App/1.txt"),
            ".claude/projects/-Users-you-Library-App/1.txt"
        );
        assert_eq!(
            unhome("{\"path\":\"/Users/jane\"}"),
            "{\"path\":\"/Users/you\"}"
        );
        assert_eq!(unhome("nothing here"), "nothing here");
    }

    #[test]
    fn develops_against_the_pretend_publora() {
        let settings = scrubbed("org_settings", vec![json!({ "mock_publora": 0 })], &[]);

        assert_eq!(settings[0]["mock_publora"], 1);
    }

    #[test]
    fn makes_an_email_domain_of_an_orgs_name() {
        assert_eq!(slug("Xhire"), "xhire");
        assert_eq!(slug("H.Ib"), "hib");
        assert_eq!(slug("Acme Labs 2"), "acmelabs2");
    }
}
