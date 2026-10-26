//! The messages of a chat with the Xsocial agent: what the user wrote, what the agent answered,
//! why it could not answer when it could not, and every tool it called while answering.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ideas::Idea;
use crate::publications::{Publication, Status};
use crate::text_enum;

/// Who a message is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    /// The agent's answer.
    Claude,
    /// Why the agent could not answer the message before it, in the app's words.
    Error,
    /// A tool the agent called while answering; its text is the tool's name.
    Tool,
    /// The chat so far, compacted at the user's asking (`/compact`): its text is the summary the
    /// agent goes on from, which it then remembers in place of the messages before; how many
    /// tokens it held before and after is its [`Compacted`].
    Compaction,
}

text_enum!(Role {
    User => "user",
    Claude => "claude",
    Error => "error",
    Tool => "tool",
    Compaction => "compaction",
});

/// How much of the agent's context a compaction freed: the tokens the chat held before it, and
/// what its summary holds after. In JSON: `{ "before": 26666, "after": 6760 }`, shown as
/// "26.7k → 6.8k tokens".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Compacted {
    pub before: u32,
    pub after: u32,
}

/// Where a tool call stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolStatus {
    Running,
    Done,
    Failed,
}

text_enum!(ToolStatus {
    Running => "running",
    Done => "done",
    Failed => "failed",
});

/// What a message references, beside its text: a snapshot of an idea of the org's, or of one of
/// its publications, as it stood when the message was sent, kept with the message and given to
/// the agent in full; on a tool call, what the tool made or read, shown as its card. Both change
/// after (an idea rewritten, a draft edited, either deleted); the snapshot keeps what the user
/// sent about. A message keeps several, at most [`MAX_ATTACHMENTS`]. Its `id` is kept only
/// for the agent to act on the original (update_publication on the draft attached); nothing is
/// read through it. In JSON:
///
/// ```json
/// { "kind": "idea", "id": "530e9c90-…", "body": "# Why we hire slowly\n…",
///   "tags": ["Hiring"], "takenAt": 1792000000000 }
/// { "kind": "publication", "id": "507f…", "status": "draft", "content": "Hiring is…",
///   "channels": ["linkedin-Tz9W5i6ZYG"], "scheduledAt": null, "firstComment": null,
///   "files": ["team.png"], "tags": ["Hiring"], "takenAt": 1792000000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Attachment {
    Idea(IdeaSnapshot),
    Publication(PublicationSnapshot),
    /// A lead on the list, as the list holds it.
    Lead(Snapshot),
    /// A file of the org's library, as the library describes it (not its bytes).
    Asset(Snapshot),
    /// One of the org's channels, with whose it is.
    Channel(Snapshot),
    /// A member of the org, with their role.
    Member(Snapshot),
    /// One of the user's settings: importance levels, instructions, the AI engine, limits, time
    /// zone.
    Setting(Snapshot),
    /// The org's strategy: whole, one of its sections, or one field of a section.
    Strategy(Snapshot),
}

/// Anything else a message references, as it stood: what it is (`id`, as the app names it), what
/// its chip says, and what it held then, as JSON. In JSON, with its `kind`:
///
/// ```json
/// { "kind": "strategy", "id": "voice.tone", "title": "Voice › Tone",
///   "data": ["warm", "plain"], "takenAt": 1792000000000 }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Snapshot {
    pub id: String,
    pub title: String,
    pub data: serde_json::Value,
    pub taken_at: i64,
}

/// An idea as it stood: its text and its tags' names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IdeaSnapshot {
    pub id: String,
    /// Markdown, as written.
    pub body: String,
    pub tags: Vec<String>,
    /// When it was taken, in milliseconds.
    pub taken_at: i64,
}

/// A publication as it stood: where it stood, its text, channels, time, first comment, its
/// files' names and its tags' names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationSnapshot {
    pub id: String,
    pub status: Status,
    pub content: String,
    /// As the org's channels name them.
    pub channels: Vec<String>,
    pub scheduled_at: Option<i64>,
    pub first_comment: Option<String>,
    /// Its files' names; "A file" for one Publora kept no name of.
    pub files: Vec<String>,
    pub tags: Vec<String>,
    pub taken_at: i64,
}

impl Attachment {
    /// `idea` as it stands at `now`.
    pub fn idea(idea: &Idea, now: i64) -> Attachment {
        Attachment::Idea(IdeaSnapshot {
            id: idea.id.clone(),
            body: idea.body.clone(),
            tags: idea.tags.iter().map(|tag| tag.name.clone()).collect(),
            taken_at: now,
        })
    }

    /// `publication` as it stands at `now`.
    pub fn publication(publication: &Publication, now: i64) -> Attachment {
        Attachment::Publication(PublicationSnapshot {
            id: publication.id.clone(),
            status: publication.status,
            content: publication.content.clone(),
            channels: publication.channels.clone(),
            scheduled_at: publication.scheduled_at,
            first_comment: publication.first_comment.clone(),
            files: publication
                .media
                .iter()
                .map(|medium| medium.name.clone().unwrap_or_else(|| "A file".to_string()))
                .collect(),
            tags: publication
                .tags
                .iter()
                .map(|tag| tag.name.clone())
                .collect(),
            taken_at: now,
        })
    }
}

/// What the window asks to attach, before it is sent: which idea or publication, by its id.
/// The desktop reads it then and keeps its snapshot ([`Attachment`]) with the message. In JSON:
/// `{ "kind": "idea", "id": "530e9c90-…" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AttachmentRef {
    pub kind: AttachmentKind,
    pub id: String,
}

/// What an attachment is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachmentKind {
    Idea,
    Publication,
    Lead,
    Asset,
    Channel,
    Member,
    Setting,
    Strategy,
}

text_enum!(AttachmentKind {
    Idea => "idea",
    Publication => "publication",
    Lead => "lead",
    Asset => "asset",
    Channel => "channel",
    Member => "member",
    Setting => "setting",
    Strategy => "strategy",
});

impl Attachment {
    /// What it is of: `Lead(…)` → `AttachmentKind::Lead`.
    pub fn kind(&self) -> AttachmentKind {
        match self {
            Attachment::Idea(_) => AttachmentKind::Idea,
            Attachment::Publication(_) => AttachmentKind::Publication,
            Attachment::Lead(_) => AttachmentKind::Lead,
            Attachment::Asset(_) => AttachmentKind::Asset,
            Attachment::Channel(_) => AttachmentKind::Channel,
            Attachment::Member(_) => AttachmentKind::Member,
            Attachment::Setting(_) => AttachmentKind::Setting,
            Attachment::Strategy(_) => AttachmentKind::Strategy,
        }
    }

    /// `snapshot` as an attachment of `kind`; an idea or a publication has a shape of its own
    /// (`Attachment::idea`, `Attachment::publication`), so `None` for those.
    pub fn snapshot(kind: AttachmentKind, snapshot: Snapshot) -> Option<Attachment> {
        match kind {
            AttachmentKind::Idea | AttachmentKind::Publication => None,
            AttachmentKind::Lead => Some(Attachment::Lead(snapshot)),
            AttachmentKind::Asset => Some(Attachment::Asset(snapshot)),
            AttachmentKind::Channel => Some(Attachment::Channel(snapshot)),
            AttachmentKind::Member => Some(Attachment::Member(snapshot)),
            AttachmentKind::Setting => Some(Attachment::Setting(snapshot)),
            AttachmentKind::Strategy => Some(Attachment::Strategy(snapshot)),
        }
    }
}

/// The most things a message references, or a tool call keeps of what it made or read: enough
/// for "compare these three drafts with this idea", few enough that the agent reads them all.
pub const MAX_ATTACHMENTS: usize = 10;

/// The kinds of image Claude reads, the only ones a message carries.
pub const IMAGE_TYPES: [&str; 4] = ["image/jpeg", "image/png", "image/gif", "image/webp"];

/// How long a chat's title is at most, in characters: enough to tell chats apart in a list.
const TITLE_CHARS: usize = 60;

/// A chat's title from its first message, as it reads (each reference as its title,
/// [`as_read`]): its first line, at most [`TITLE_CHARS`] characters, cut at a word with "…" when
/// longer. Counts characters, not bytes, so Arabic is cut as fairly as English.
///
/// | first message                                         | title                        |
/// | ----------------------------------------------------- | ---------------------------- |
/// | `Which leads posted today?`                           | `Which leads posted today?`  |
/// | `Rewrite my notes\nabout Jane, shorter`               | `Rewrite my notes`           |
/// | `@[Why we hire slowly](idea:i1) draft it`             | `Why we hire slowly draft it` |
/// | 80 characters of words                                | the words that fit, then `…` |
/// | one 80-character word                                 | its first 60 characters, `…` |
pub fn title(message: &str) -> String {
    let read = as_read(message);
    let line = read.trim().lines().next().unwrap_or_default().trim();
    if line.chars().count() <= TITLE_CHARS {
        return line.to_string();
    }
    let cut: String = line.chars().take(TITLE_CHARS).collect();
    let at_word = cut
        .rsplit_once(' ')
        .map_or(cut.as_str(), |(words, _)| words);
    format!("{}…", at_word.trim_end())
}

/// A message's text as it reads, each reference marker in it as its title. A marker is how the
/// window keeps a reference in the text (packages/ui/src/agent/reference.ts): "@[", the title
/// with "\" and "]" escaped by a "\", "](", a kind in lower kebab-case, ":", an id with no
/// spaces, ")". What only looks like one stays as written.
///
/// | text                                       | as read                        |
/// | ------------------------------------------ | ------------------------------ |
/// | `@[Why we hire slowly](idea:i1) draft it`  | `Why we hire slowly draft it`  |
/// | `@[Hire \]slowly\\](publication:g1)`       | `Hire ]slowly\`                |
/// | `mail me@[x] now`                          | `mail me@[x] now` (no link)    |
/// | `@[x](Idea:i1)`                            | as written (a kind is lower case) |
pub fn as_read(text: &str) -> String {
    let mut read = String::with_capacity(text.len());
    let mut rest = text;
    // Each "@[" is a marker's start, or only text: either way, what comes before it is text.
    while let Some(at) = rest.find("@[") {
        read.push_str(&rest[..at]);
        match marker(&rest[at..]) {
            Some((title, length)) => {
                read.push_str(&title);
                rest = &rest[at + length..];
            }
            None => {
                read.push_str("@[");
                rest = &rest[at + 2..];
            }
        }
    }
    read.push_str(rest);
    read
}

/// The marker `text` starts with (its "@[" first): its title, unescaped, and how many bytes the
/// whole marker takes; `None` when what follows isn't one.
///
///   `@[Hire \]slowly](idea:i1) more` → (`Hire ]slowly`, 25): "]" at byte 15, "(" at 16, the
///   link "idea:i1" 7 bytes from 17, ")" at 24: 15 + 2 + 7 + 1 = 25
fn marker(text: &str) -> Option<(String, usize)> {
    // The title: from past "@[" up to the first "]" no "\" escapes.
    let mut title = String::new();
    let mut chars = text.char_indices().skip(2);
    let close = loop {
        let (at, next) = chars.next()?;
        match next {
            '\\' => title.push(chars.next()?.1),
            ']' => break at,
            other => title.push(other),
        }
    };
    // Then "(kind:id)" at once, the id up to the first ")".
    let link = text[close + 1..].strip_prefix('(')?;
    let end = link.find(')')?;
    let (kind, id) = link[..end].split_once(':')?;
    if !is_kind(kind) || id.is_empty() || id.contains(char::is_whitespace) {
        return None;
    }
    // "]" and "(" take a byte each, as does ")" after the link's `end` bytes.
    Some((title, close + 2 + end + 1))
}

/// Whether `kind` is a kind's name: lower-case letters and dashes, a letter first ("idea",
/// "content-tag"; not "", "-idea" or "Idea").
fn is_kind(kind: &str) -> bool {
    kind.starts_with(|first: char| first.is_ascii_lowercase())
        && kind
            .chars()
            .all(|each| each.is_ascii_lowercase() || each == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    // An attachment keeps what it was about as it stood, tagged by its kind in JSON, and reads
    // back the same.
    #[test]
    fn keeps_a_snapshot_of_anything_else_by_its_kind() {
        let voice = Snapshot {
            id: "voice.tone".to_string(),
            title: "Voice › Tone".to_string(),
            data: serde_json::json!(["warm", "plain"]),
            taken_at: 7,
        };
        let attached = Attachment::snapshot(AttachmentKind::Strategy, voice).unwrap();
        let json = serde_json::to_value(&attached).unwrap();

        assert_eq!(json["kind"], "strategy");
        assert_eq!(json["title"], "Voice › Tone");
        assert_eq!(attached.kind(), AttachmentKind::Strategy);
        assert_eq!(
            serde_json::from_value::<Attachment>(json).unwrap(),
            attached
        );
        assert!(
            Attachment::snapshot(
                AttachmentKind::Idea,
                Snapshot {
                    id: "i1".to_string(),
                    title: "Hi".to_string(),
                    data: serde_json::Value::Null,
                    taken_at: 0,
                }
            )
            .is_none()
        );
    }

    #[test]
    fn keeps_a_snapshot_of_what_a_message_is_about() {
        let idea = Idea {
            id: "i1".to_string(),
            group_id: "g".to_string(),
            position: 0,
            body: "# Why we hire slowly".to_string(),
            created_by: "jane".to_string(),
            tags: vec![crate::ideas::ContentTag {
                id: "t1".to_string(),
                name: "Hiring".to_string(),
                created_at: 0,
            }],
            ref_ids: Vec::new(),
            issues: Vec::new(),
            created_at: 0,
            updated_at: 0,
        };
        let attached = Attachment::idea(&idea, 7);
        let json = serde_json::to_value(&attached).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "kind": "idea", "id": "i1", "body": "# Why we hire slowly",
                                "tags": ["Hiring"], "takenAt": 7 })
        );
        assert_eq!(
            serde_json::from_value::<Attachment>(json).unwrap(),
            attached
        );
    }

    #[test]
    fn titles_a_chat_by_the_start_of_its_first_message() {
        assert_eq!(
            title("  Which leads posted today?  "),
            "Which leads posted today?"
        );
        assert_eq!(
            title("Rewrite my notes\nabout Jane, shorter"),
            "Rewrite my notes"
        );
        let words = "word ".repeat(16);
        assert_eq!(title(&words), format!("{}…", "word ".repeat(12).trim_end()));
        let one = "a".repeat(80);
        assert_eq!(title(&one), format!("{}…", "a".repeat(60)));
        assert_eq!(
            title("مين من العملاء نزل بوست النهارده؟"),
            "مين من العملاء نزل بوست النهارده؟"
        );
        assert_eq!(
            title("@[Why we hire slowly](idea:i1) draft a post from it"),
            "Why we hire slowly draft a post from it"
        );
    }

    // A reference reads as its title, an escaped "]" or "\" as itself; what only looks like a
    // marker stays as written.
    #[test]
    fn reads_each_reference_as_its_title() {
        assert_eq!(
            as_read("Compare @[A](publication:g1) and @[B](publication:g2)."),
            "Compare A and B."
        );
        assert_eq!(as_read(r"@[Hire \]slowly\\](idea:i1)"), r"Hire ]slowly\");
        assert_eq!(as_read("@[نوظف ببطء](idea:i1)!"), "نوظف ببطء!");
        for kept in [
            "mail me@[x] now",
            "@[x](Idea:i1)",
            "@[x](idea:)",
            "@[x](idea:a b)",
            "@[x (idea:i1)",
        ] {
            assert_eq!(as_read(kept), kept);
        }
    }
}
