//! What chat's routes allow, pure (docs/chat.md, §2), so it is tested natively: who sees a
//! conversation, who may change it and how, and what a channel's name and topic may be.
//!
//! | change      | public channel        | private channel | DM    | #general | archived |
//! | ----------- | --------------------- | --------------- | ----- | -------- | -------- |
//! | join        | anyone                | no one (added)  | no    | anyone   | no       |
//! | leave       | its members           | its members     | no    | no       | yes      |
//! | rename      | its members           | its members     | no    | no       | no       |
//! | set topic   | its members           | its members     | no    | yes      | no       |
//! | archive     | its members, admins   | its members     | no    | no       | no       |
//! | add members | its members           | its members     | no    | yes      | no       |

use xsocial_core::conversations::access::ChannelAccess;
use xsocial_core::conversations::conversation::{Conversation, MAX_TOPIC_CHARS};
use xsocial_core::conversations::kind::ConversationKind;
use xsocial_core::conversations::mentions::Mentions;
use xsocial_core::conversations::message::MAX_TEXT_CHARS;
use xsocial_core::conversations::name::{GENERAL, make_channel_name};
use xsocial_core::ids::UserId;

use crate::http::Refusal;

/// The longest emoji a reaction takes, in bytes: a family or a flag joins several characters,
/// none past 32 bytes.
const MAX_EMOJI_BYTES: usize = 32;

/// The longest file name kept, in characters, as the agent's chats keep theirs.
const MAX_FILE_NAME_CHARS: usize = 200;

/// The most bytes a file holds: 10 MB, a long PDF or a deck.
const MAX_FILE_BYTES: usize = 10 * 1024 * 1024;

/// The most files a message carries.
pub const MAX_FILES_PER_MESSAGE: usize = 10;

/// What a member asks of a conversation they see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Join,
    Leave,
    Rename,
    SetTopic,
    Archive,
    AddMembers,
}

/// Who asks for a change: the member, and whether they are one of the org's admins.
pub struct Asker<'a> {
    pub member: &'a UserId,
    pub is_admin: bool,
}

/// Whether `member` sees `conversation`: every member sees a public channel; only its members
/// see a private channel or a DM, an admin no more than anyone.
pub fn is_visible(conversation: &Conversation, member: &UserId) -> bool {
    let is_public = conversation.kind == ConversationKind::Channel
        && conversation.access == Some(ChannelAccess::Public);
    is_public || conversation.members.contains(member)
}

/// Checks that `asker` may make `change` to `conversation`, which they see; the refusal says
/// why not, as the table above:
///
/// - a DM takes none of them (400);
/// - `#general` is never left, renamed or archived (409);
/// - an archived channel is only left (409);
/// - one joins a public channel only, and leaves only what one is in (409);
/// - only its members change a channel, and admins archive a public one too (403).
pub fn check_change(
    conversation: &Conversation,
    asker: &Asker<'_>,
    change: Change,
) -> Result<(), Refusal> {
    if conversation.kind == ConversationKind::Direct {
        return Err(refuse_in_direct(change));
    }
    let channel = format!("#{}", conversation.name.as_deref().unwrap_or_default());
    if conversation.name.as_deref() == Some(GENERAL) {
        check_general(change)?;
    }
    if conversation.archived_at.is_some() && change != Change::Leave {
        return Err(Refusal::new(409, format!("{channel} is archived.")));
    }
    let is_member = conversation.members.contains(asker.member);
    match change {
        Change::Join if conversation.access != Some(ChannelAccess::Public) => Err(Refusal::new(
            403,
            format!("{channel} is private: one of its members adds you."),
        )),
        Change::Join => Ok(()),
        Change::Leave if !is_member => Err(Refusal::new(409, format!("You aren't in {channel}."))),
        Change::Archive
            if !is_member
                && !(asker.is_admin && conversation.access == Some(ChannelAccess::Public)) =>
        {
            Err(Refusal::new(403, format!("Join {channel} first.")))
        }
        Change::Rename | Change::SetTopic | Change::AddMembers if !is_member => {
            Err(Refusal::new(403, format!("Join {channel} first.")))
        }
        _ => Ok(()),
    }
}

/// Checks that `writer` may write in `conversation`, or edit or delete there what they wrote:
/// only its members, a DM's included (403, "Join #sales first."), and never in an archived
/// channel (409).
pub fn check_writing(conversation: &Conversation, writer: &UserId) -> Result<(), Refusal> {
    let channel = format!("#{}", conversation.name.as_deref().unwrap_or_default());
    if conversation.archived_at.is_some() {
        return Err(Refusal::new(409, format!("{channel} is archived.")));
    }
    if !conversation.members.contains(writer) {
        return Err(Refusal::new(403, format!("Join {channel} to write in it.")));
    }
    Ok(())
}

/// Trims a message's text: at most [`MAX_TEXT_CHARS`] characters, and not empty unless the
/// message carries `file_count` files; else a 400. (" Hi ", 0) → "Hi"; ("", 1) → "".
pub fn clean_message_text(typed: &str, file_count: usize) -> Result<String, Refusal> {
    let text = typed.trim();
    if text.is_empty() && file_count == 0 {
        return Err(Refusal::bad_request(
            "Write something, or attach a file, to send.",
        ));
    }
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(Refusal::bad_request(format!(
            "A message holds {MAX_TEXT_CHARS} characters at most: split it in two."
        )));
    }
    Ok(text.to_string())
}

/// Trims an emoji given as a reaction: 1 to [`MAX_EMOJI_BYTES`] bytes with no space in it, or a
/// 400. " 👍 " → "👍"; "" and "a b" → refused.
pub fn clean_emoji(typed: &str) -> Result<String, Refusal> {
    let emoji = typed.trim();
    let is_valid =
        !emoji.is_empty() && emoji.len() <= MAX_EMOJI_BYTES && !emoji.contains(char::is_whitespace);
    if !is_valid {
        return Err(Refusal::bad_request("React with one emoji."));
    }
    Ok(emoji.to_string())
}

/// Trims a file's name: 1 to [`MAX_FILE_NAME_CHARS`] characters, naming no folder, or a 400.
/// " plan.pdf " → "plan.pdf"; "notes/q3.md" and ".." → refused.
pub fn clean_file_name(typed: &str) -> Result<String, Refusal> {
    let name = typed.trim();
    if name.is_empty() || name.chars().count() > MAX_FILE_NAME_CHARS {
        return Err(Refusal::bad_request(format!(
            "Name the file in 1 to {MAX_FILE_NAME_CHARS} characters."
        )));
    }
    if name.contains(['/', '\\']) || name == "." || name == ".." {
        return Err(Refusal::bad_request("A file's name names no folder."));
    }
    Ok(name.to_string())
}

/// Checks a file's size: 1 byte to [`MAX_FILE_BYTES`], or a 400.
pub fn check_file_size(size: usize) -> Result<(), Refusal> {
    if size == 0 || size > MAX_FILE_BYTES {
        return Err(Refusal::bad_request("A file holds 1 byte to 10 MB."));
    }
    Ok(())
}

/// Resolves whom a message `author` writes in `conversation` mentions, from what its text says
/// (core's `find_mentions`), sorted, each once, never the author:
///
/// - `@channel` and `@here` mention every member of the conversation;
/// - a member named is mentioned when they read it: anyone, in a public channel (the caller
///   leaves out who isn't of the org), else its members only.
pub fn resolve_mentions(
    conversation: &Conversation,
    author: &UserId,
    mentions: &Mentions,
) -> Vec<UserId> {
    let is_public = conversation.access == Some(ChannelAccess::Public);
    let mut mentioned: Vec<UserId> = mentions
        .members
        .iter()
        .filter(|member| is_public || conversation.members.contains(member))
        .cloned()
        .collect();
    if mentions.channel || mentions.here {
        mentioned.extend(conversation.members.iter().cloned());
    }
    mentioned.retain(|member| member != author);
    // Each once: `dedup` drops repeats side by side, which sorting puts together.
    mentioned.sort();
    mentioned.dedup();
    mentioned
}

/// Makes a channel's name from what a member typed (core's `make_channel_name`), or a 400 when
/// nothing is left of it: "Sales Team" → "sales-team"; "#!" → refused.
pub fn clean_channel_name(typed: &str) -> Result<String, Refusal> {
    make_channel_name(typed)
        .ok_or_else(|| Refusal::bad_request("Name the channel with a letter or a digit."))
}

/// Trims a channel's topic: `None` for an empty one (no topic), or a 400 past
/// [`MAX_TOPIC_CHARS`] characters. " Deals " → Some("Deals"); "  " → None.
pub fn clean_topic(typed: &str) -> Result<Option<String>, Refusal> {
    let topic = typed.trim();
    if topic.chars().count() > MAX_TOPIC_CHARS {
        return Err(Refusal::bad_request(format!(
            "Say what the channel is for in {MAX_TOPIC_CHARS} characters at most."
        )));
    }
    Ok((!topic.is_empty()).then(|| topic.to_string()))
}

/// Refuses `change` to a DM: its members are fixed, it has no name or topic, and it stays.
fn refuse_in_direct(change: Change) -> Refusal {
    let reason = match change {
        Change::Join | Change::AddMembers => {
            "A DM's members are fixed: open another DM with everyone you want in it."
        }
        Change::Leave => "A DM is never left: mute or hide it instead.",
        Change::Rename | Change::SetTopic => "A DM has no name or topic.",
        Change::Archive => "A DM is never archived.",
    };
    Refusal::bad_request(reason)
}

/// Checks `change` to `#general`, where everyone is reachable: never left, renamed or archived.
fn check_general(change: Change) -> Result<(), Refusal> {
    let reason = match change {
        Change::Leave => "Everyone stays in #general.",
        Change::Rename => "#general keeps its name.",
        Change::Archive => "#general is never archived.",
        Change::Join | Change::SetTopic | Change::AddMembers => return Ok(()),
    };
    Err(Refusal::new(409, reason))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The user of this id, for a test to name.
    fn parse_user_id(text: &str) -> UserId {
        UserId::parse(text).unwrap()
    }

    /// A channel named `name`, of `access`, whose members are `members`.
    fn make_channel(name: &str, access: ChannelAccess, members: &[&str]) -> Conversation {
        Conversation {
            id: xsocial_core::ids::ConversationId::parse("c1").unwrap(),
            kind: ConversationKind::Channel,
            name: Some(name.to_string()),
            topic: None,
            access: Some(access),
            members: members.iter().map(|member| parse_user_id(member)).collect(),
            created_by: parse_user_id("jane"),
            created_at: 1,
            archived_at: None,
        }
    }

    /// The status `asker` is refused `change` to `conversation` with; `None` when it is allowed.
    fn read_refusal_status(
        conversation: &Conversation,
        asker: &Asker<'_>,
        change: Change,
    ) -> Option<u16> {
        check_change(conversation, asker, change)
            .err()
            .map(|refusal| refusal.status)
    }

    #[test]
    fn shows_a_public_channel_to_all_and_the_rest_to_their_members() {
        let omar = parse_user_id("omar");
        let jane = parse_user_id("jane");
        assert!(is_visible(
            &make_channel("sales", ChannelAccess::Public, &[]),
            &omar
        ));
        let private = make_channel("deals", ChannelAccess::Private, &["jane"]);
        assert!(is_visible(&private, &jane));
        assert!(!is_visible(&private, &omar));
    }

    #[test]
    fn lets_members_change_a_channel_and_others_only_join_a_public_one() {
        let jane = parse_user_id("jane");
        let omar = parse_user_id("omar");
        let member = Asker {
            member: &jane,
            is_admin: false,
        };
        let outsider = Asker {
            member: &omar,
            is_admin: false,
        };
        let public = make_channel("sales", ChannelAccess::Public, &["jane"]);

        for change in [
            Change::Rename,
            Change::SetTopic,
            Change::AddMembers,
            Change::Leave,
        ] {
            assert_eq!(
                read_refusal_status(&public, &member, change),
                None,
                "{change:?}"
            );
        }
        assert_eq!(read_refusal_status(&public, &outsider, Change::Join), None);
        assert_eq!(
            read_refusal_status(&public, &outsider, Change::Rename),
            Some(403)
        );
        assert_eq!(
            read_refusal_status(&public, &outsider, Change::Leave),
            Some(409)
        );

        let private = make_channel("deals", ChannelAccess::Private, &["jane"]);
        assert_eq!(
            read_refusal_status(&private, &outsider, Change::Join),
            Some(403)
        );
    }

    #[test]
    fn lets_an_admin_archive_a_public_channel_they_are_not_in() {
        let omar = parse_user_id("omar");
        let admin = Asker {
            member: &omar,
            is_admin: true,
        };
        let public = make_channel("sales", ChannelAccess::Public, &["jane"]);
        assert_eq!(read_refusal_status(&public, &admin, Change::Archive), None);
        assert_eq!(
            read_refusal_status(&public, &admin, Change::Rename),
            Some(403)
        );
    }

    #[test]
    fn keeps_general_open_to_everyone() {
        let jane = parse_user_id("jane");
        let member = Asker {
            member: &jane,
            is_admin: true,
        };
        let general = make_channel(GENERAL, ChannelAccess::Public, &["jane"]);
        for change in [Change::Leave, Change::Rename, Change::Archive] {
            assert_eq!(
                read_refusal_status(&general, &member, change),
                Some(409),
                "{change:?}"
            );
        }
        assert_eq!(
            read_refusal_status(&general, &member, Change::SetTopic),
            None
        );
    }

    #[test]
    fn only_lets_an_archived_channel_be_left() {
        let jane = parse_user_id("jane");
        let member = Asker {
            member: &jane,
            is_admin: false,
        };
        let mut archived = make_channel("old", ChannelAccess::Public, &["jane"]);
        archived.archived_at = Some(2);
        assert_eq!(read_refusal_status(&archived, &member, Change::Leave), None);
        assert_eq!(
            read_refusal_status(&archived, &member, Change::Rename),
            Some(409)
        );
        assert_eq!(
            read_refusal_status(&archived, &member, Change::Archive),
            Some(409)
        );
    }

    #[test]
    fn refuses_every_change_to_a_dm() {
        let jane = parse_user_id("jane");
        let member = Asker {
            member: &jane,
            is_admin: true,
        };
        let mut direct = make_channel("", ChannelAccess::Private, &["jane", "omar"]);
        direct.kind = ConversationKind::Direct;
        direct.name = None;
        direct.access = None;
        for change in [
            Change::Join,
            Change::Leave,
            Change::Rename,
            Change::SetTopic,
            Change::Archive,
            Change::AddMembers,
        ] {
            assert_eq!(
                read_refusal_status(&direct, &member, change),
                Some(400),
                "{change:?}"
            );
        }
    }

    #[test]
    fn lets_only_members_write_and_never_in_an_archived_channel() {
        let jane = parse_user_id("jane");
        let omar = parse_user_id("omar");
        let mut channel = make_channel("sales", ChannelAccess::Public, &["jane"]);
        assert!(check_writing(&channel, &jane).is_ok());
        assert_eq!(check_writing(&channel, &omar).unwrap_err().status, 403);
        channel.archived_at = Some(2);
        assert_eq!(check_writing(&channel, &jane).unwrap_err().status, 409);
    }

    #[test]
    fn cleans_a_message_text() {
        assert_eq!(clean_message_text("  Hi  ", 0).unwrap(), "Hi");
        assert_eq!(clean_message_text(" \n ", 0).unwrap_err().status, 400);
        assert_eq!(clean_message_text("", 1).unwrap(), "", "only a file");
        assert_eq!(
            clean_message_text(&"x".repeat(MAX_TEXT_CHARS + 1), 0)
                .unwrap_err()
                .status,
            400
        );
    }

    #[test]
    fn cleans_an_emoji_and_a_file() {
        assert_eq!(clean_emoji(" 👍 ").unwrap(), "👍");
        assert_eq!(clean_emoji("").unwrap_err().status, 400);
        assert_eq!(clean_emoji("a b").unwrap_err().status, 400);
        assert_eq!(clean_file_name(" plan.pdf ").unwrap(), "plan.pdf");
        for name in ["notes/q3.md", "..", ""] {
            assert_eq!(clean_file_name(name).unwrap_err().status, 400, "{name}");
        }
        assert!(check_file_size(1).is_ok());
        assert_eq!(check_file_size(0).unwrap_err().status, 400);
        assert_eq!(check_file_size(MAX_FILE_BYTES + 1).unwrap_err().status, 400);
    }

    #[test]
    fn mentions_who_reads_it_and_everyone_for_channel() {
        let jane = parse_user_id("jane");
        let private = make_channel("deals", ChannelAccess::Private, &["jane", "omar"]);
        let named = Mentions {
            members: vec![parse_user_id("omar"), parse_user_id("lina"), jane.clone()],
            channel: false,
            here: false,
        };
        assert_eq!(
            resolve_mentions(&private, &jane, &named),
            [parse_user_id("omar")],
            "lina doesn't read it, and jane wrote it"
        );
        let public = make_channel("sales", ChannelAccess::Public, &["jane"]);
        assert_eq!(
            resolve_mentions(&public, &jane, &named),
            [parse_user_id("lina"), parse_user_id("omar")]
        );
        let everyone = Mentions {
            members: Vec::new(),
            channel: true,
            here: false,
        };
        assert_eq!(
            resolve_mentions(&private, &jane, &everyone),
            [parse_user_id("omar")]
        );
    }

    #[test]
    fn cleans_a_name_and_a_topic() {
        assert_eq!(clean_channel_name("Sales Team").unwrap(), "sales-team");
        assert_eq!(clean_channel_name("#!").unwrap_err().status, 400);
        assert_eq!(clean_topic(" Deals ").unwrap().as_deref(), Some("Deals"));
        assert_eq!(clean_topic("  ").unwrap(), None);
        assert_eq!(
            clean_topic(&"x".repeat(MAX_TOPIC_CHARS + 1))
                .unwrap_err()
                .status,
            400
        );
    }
}
