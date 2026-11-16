//! What changed in an org, named, so a desktop reloads only what shows it: the API tells the
//! org's desktops after each write which topic it wrote (api/src/object.rs, over their
//! WebSocket), the desktop tells its window the same after its own actions (desktop's state.rs),
//! and each screen of the window reloads for its own topics alone. A message recorded in a chat
//! reloads that chat, not the ideas, the tags and the settings.
//!
//! ```text
//!   POST /v1/orgs/acme/leads            → "changed:leads"          → Leads, the sidebar's count
//!   PUT  /v1/orgs/acme/strategy/draft   → "changed:strategy"       → the Strategy page
//!   POST /v1/orgs/acme/chats/c1/messages → "changed:chats"         → the chat
//! ```

use crate::text_enum;

/// What a write changed, as a screen shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Topic {
    /// The leads on the list, their notes and research.
    Leads,
    /// The companies followed, who is assigned each, and the leads who work at each.
    Companies,
    /// The tags of activities, and how they rank; and those of leads and of companies.
    Tags,
    /// The leads' activity: the feed, the review, what was engaged with, who viewed a profile.
    Activities,
    /// The proposals written for activities.
    Proposals,
    /// The engagements scheduled, sent or failed.
    Schedules,
    /// The engagements recorded as made.
    Engagements,
    /// The runs and what they collected.
    Runs,
    /// The org's settings, secrets and GitHub repositories, and the member's own settings.
    Settings,
    /// The org's members and invitations.
    Members,
    /// The org's strategy and the members' own, and their drafts.
    Strategy,
    /// The ideas and their groups.
    Ideas,
    /// The content tags of ideas, refs and posts.
    ContentTags,
    /// The org's posts and how they did.
    Publications,
    /// The refs saved to learn from.
    Refs,
    /// The library's files.
    Assets,
    /// The org's channels on Publora.
    Channels,
    /// The org's advocates, chosen from its accounts, and what each commits to.
    Advocates,
    /// The member's chats with the agent and their messages.
    Chats,
    /// What the agent knows of the member: their files and links.
    Knowledge,
    /// The org's skills.
    Skills,
    /// The issues and their comments.
    Issues,
    /// The issues' labels.
    IssueLabels,
    /// The projects issues belong to.
    Projects,
    /// A pull request's changed files, ordered by layer: a diff started, built or failed.
    Diffs,
    /// The highlights and comments on a pull request's lines, and their replies.
    Annotations,
    /// The desktop app's own update, downloading or ready to install: told by the desktop to its
    /// window alone, never by the API.
    Update,
    /// Anything else (the move of a device's data to the cloud): every screen reloads.
    Everything,
}

text_enum!(Topic {
    Leads => "leads",
    Companies => "companies",
    Tags => "tags",
    Activities => "activities",
    Proposals => "proposals",
    Schedules => "schedules",
    Engagements => "engagements",
    Runs => "runs",
    Settings => "settings",
    Members => "members",
    Strategy => "strategy",
    Ideas => "ideas",
    ContentTags => "content-tags",
    Publications => "publications",
    Refs => "refs",
    Assets => "assets",
    Channels => "channels",
    Advocates => "advocates",
    Chats => "chats",
    Knowledge => "knowledge",
    Skills => "skills",
    Issues => "issues",
    IssueLabels => "issue-labels",
    Projects => "projects",
    Diffs => "diffs",
    Annotations => "annotations",
    Update => "update",
    Everything => "everything",
});

/// Every topic, to read one back from its text.
pub const TOPICS: [Topic; 28] = [
    Topic::Leads,
    Topic::Companies,
    Topic::Tags,
    Topic::Activities,
    Topic::Proposals,
    Topic::Schedules,
    Topic::Engagements,
    Topic::Runs,
    Topic::Settings,
    Topic::Members,
    Topic::Strategy,
    Topic::Ideas,
    Topic::ContentTags,
    Topic::Publications,
    Topic::Refs,
    Topic::Assets,
    Topic::Channels,
    Topic::Advocates,
    Topic::Chats,
    Topic::Knowledge,
    Topic::Skills,
    Topic::Issues,
    Topic::IssueLabels,
    Topic::Projects,
    Topic::Diffs,
    Topic::Annotations,
    Topic::Update,
    Topic::Everything,
];

impl Topic {
    /// The topic of `text`; none for a text no topic has.
    ///
    ///   "content-tags" → ContentTags; "Leads" → none
    pub fn of(text: &str) -> Option<Topic> {
        TOPICS.into_iter().find(|topic| topic.as_str() == text)
    }
}

/// What a write to an org's path changed, by the path's segments after `/v1/orgs/<org>/`: its
/// first segment's topic, a member's own under `me/` by the second's. A path no screen shows
/// apart (the import of a device's data) changes everything. Taking leads off the list, or
/// putting them back, changes the review of their activities and their companies' leads too;
/// linking leads to a company changes both the company and the leads.
///
/// | segments                        | topics                       |
/// | ------------------------------- | ---------------------------- |
/// | `leads`, `notes/n1`             | leads                        |
/// | `leads/archive`, `leads/remove` | leads, activities, companies |
/// | `leads/owner`                   | leads, activities, proposals, schedules |
/// | `companies`, `companies/c1/assignee` | companies               |
/// | `companies/c1/leads`, `companies/c1/leads/remove` | companies, leads |
/// | `lead-tags/t1`, `company-tags`  | tags, and leads or companies |
/// | `leads/l1/tags`, `companies/c1/tags` | leads, companies     |
/// | `review/a1/settle`              | activities                |
/// | `me/settings`, `secrets/apify`  | settings                  |
/// | `publora/keys/k1`               | settings                  |
/// | `publora/accounts/a1/owner`     | settings, channels, advocates |
/// | `advocates`, `advocates/a1`     | advocates                 |
/// | `boost-parts/b1/cancel`         | schedules                 |
/// | `publications/p1`, `publications/p1/schedule`, `publications/p1/boost/comments`, `boost-comments/c1` | publications, schedules (its boost) |
/// | `repositories/r1`               | settings                  |
/// | `me/strategy/draft`             | strategy                  |
/// | `chats/c1/messages`, `messages/m1/tool` | chats             |
/// | `ideas/d1`, `idea-comments/c1`  | ideas, issues             |
/// | `issues/i1`, `issue-comments/c1` | issues, ideas            |
/// | `issue-labels`                  | issue-labels              |
/// | `projects/p1`                   | projects                  |
/// | `repositories/r1/pulls/118/diffs`, `diffs/d1/lease` | diffs |
/// | `repositories/r1/pulls/118/annotations`, `annotations/a1`, `annotation-replies/p1` | annotations |
/// | `imports/i1/rows`               | everything                |
pub fn topics_of(segments: &[&str]) -> Vec<Topic> {
    // A lead off the list (or back on it) takes its activities out of the review (or back),
    // and off its companies' leads (or back).
    if let ["leads", "archive" | "unarchive" | "remove"] = segments {
        return vec![Topic::Leads, Topic::Activities, Topic::Companies];
    }
    // A lead given to another member takes its review to them, its unsettled proposals back to
    // be written, and the previous owner's waiting schedules off their queue.
    if let ["leads", "owner"] = segments {
        return vec![
            Topic::Leads,
            Topic::Activities,
            Topic::Proposals,
            Topic::Schedules,
        ];
    }
    // A lead linked to a company (or unlinked) shows on both: the company's leads, the lead's
    // companies.
    if let ["companies", _, "leads", ..] = segments {
        return vec![Topic::Companies, Topic::Leads];
    }
    // A lead's or company's tag renamed (or removed) shows on each it is on.
    match segments {
        ["lead-tags", ..] => return vec![Topic::Tags, Topic::Leads],
        ["company-tags", ..] => return vec![Topic::Tags, Topic::Companies],
        _ => {}
    }
    // A diff started on a repository's pull request is the diffs', not the settings'; an
    // annotation made on one, the annotations'.
    if let ["repositories", _, "pulls", _, "diffs", ..] = segments {
        return vec![Topic::Diffs];
    }
    if let ["repositories", _, "pulls", _, "annotations", ..] = segments {
        return vec![Topic::Annotations];
    }
    // A publication sent, taken back or deleted, or its boost chosen or its comments written or
    // approved, plans or cancels its boost's parts: schedules. A delete is the publication's own
    // path, as its edits are: those change no boost, but a reload of the schedules costs little.
    if let [
        "publications",
        _,
        "schedule" | "publish" | "unschedule" | "boost",
        ..,
    ]
    | ["publications", _]
    | ["boost-comments", ..] = segments
    {
        return vec![Topic::Publications, Topic::Schedules];
    }
    // An account's owner is the composer's channel's too, and says whose advocate it is: all
    // three lists show it.
    if let ["publora", "accounts", _, "owner"] = segments {
        return vec![Topic::Settings, Topic::Channels, Topic::Advocates];
    }
    let (first, second) = match segments {
        ["me", second, ..] => ("me", *second),
        [first, ..] => (*first, ""),
        [] => return vec![Topic::Everything],
    };
    let topic = match (first, second) {
        ("me", "strategy") => Topic::Strategy,
        ("me", _) => Topic::Settings,
        ("leads" | "notes" | "researches", _) => Topic::Leads,
        ("companies", _) => Topic::Companies,
        ("tags", _) => Topic::Tags,
        (
            "activities" | "feed" | "review" | "engaged" | "profile-views" | "blacklist"
            | "responses",
            _,
        ) => Topic::Activities,
        ("proposals", _) => Topic::Proposals,
        ("schedules", _) => Topic::Schedules,
        ("engagements", _) => Topic::Engagements,
        ("runs" | "scrapes" | "analytics", _) => Topic::Runs,
        ("settings" | "secrets" | "publora" | "repositories", _) => Topic::Settings,
        ("members" | "invitations", _) => Topic::Members,
        ("strategy", _) => Topic::Strategy,
        ("ideas" | "idea-groups" | "idea-comments", _) => Topic::Ideas,
        ("content-tags", _) => Topic::ContentTags,
        ("publications" | "insights", _) => Topic::Publications,
        ("refs", _) => Topic::Refs,
        ("assets", _) => Topic::Assets,
        ("channels", _) => Topic::Channels,
        ("advocates", _) => Topic::Advocates,
        ("boost-parts", _) => Topic::Schedules,
        ("chats" | "messages", _) => Topic::Chats,
        ("knowledge" | "files" | "links", _) => Topic::Knowledge,
        ("skills", _) => Topic::Skills,
        ("issues" | "issue-comments", _) => Topic::Issues,
        ("issue-labels", _) => Topic::IssueLabels,
        ("projects", _) => Topic::Projects,
        ("diffs", _) => Topic::Diffs,
        ("annotations" | "annotation-replies", _) => Topic::Annotations,
        _ => Topic::Everything,
    };
    with_shown(topic)
}

/// `topic`, and the one that shows it too: an idea's card shows its issues' status and who has
/// them, and an issue names its ideas, so a write to either changes both.
///
///   Issues → [Issues, Ideas]; Ideas → [Ideas, Issues]; Leads → [Leads]
fn with_shown(topic: Topic) -> Vec<Topic> {
    match topic {
        Topic::Issues => vec![Topic::Issues, Topic::Ideas],
        Topic::Ideas => vec![Topic::Ideas, Topic::Issues],
        _ => vec![topic],
    }
}

/// The message telling a desktop what changed: "changed:" and the topics, comma-separated.
///
///   [Leads] → "changed:leads"; [Schedules, Publications] → "changed:schedules,publications"
pub fn message_of(topics: &[Topic]) -> String {
    let named: Vec<&str> = topics.iter().map(|topic| topic.as_str()).collect();
    format!("changed:{}", named.join(","))
}

/// The topics a message names; none for a message that is no change ("pong"). A topic this
/// build doesn't know (a newer API's) reads as everything, so nothing is missed; so does a bare
/// "changed", an older API's, which named none.
///
///   "changed:leads" → [Leads]; "changed:leads,zebras" → [Leads, Everything];
///   "changed" → [Everything]; "pong" → none
pub fn read_message(message: &str) -> Option<Vec<Topic>> {
    if message == "changed" {
        return Some(vec![Topic::Everything]);
    }
    let topics = message.strip_prefix("changed:")?;
    Some(
        topics
            .split(',')
            .map(|text| Topic::of(text).unwrap_or(Topic::Everything))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_what_a_path_changed() {
        assert_eq!(topics_of(&["leads"]), [Topic::Leads]);
        assert_eq!(
            topics_of(&["leads", "owner"]),
            [
                Topic::Leads,
                Topic::Activities,
                Topic::Proposals,
                Topic::Schedules
            ]
        );
        assert_eq!(
            topics_of(&["leads", "archive"]),
            [Topic::Leads, Topic::Activities, Topic::Companies]
        );
        assert_eq!(
            topics_of(&["leads", "remove"]),
            [Topic::Leads, Topic::Activities, Topic::Companies]
        );
        assert_eq!(topics_of(&["companies"]), [Topic::Companies]);
        assert_eq!(
            topics_of(&["companies", "c1", "assignee"]),
            [Topic::Companies]
        );
        assert_eq!(
            topics_of(&["companies", "c1", "leads", "remove"]),
            [Topic::Companies, Topic::Leads]
        );
        assert_eq!(topics_of(&["lead-tags", "t1"]), [Topic::Tags, Topic::Leads]);
        assert_eq!(
            topics_of(&["company-tags"]),
            [Topic::Tags, Topic::Companies]
        );
        assert_eq!(topics_of(&["leads", "l1", "tags"]), [Topic::Leads]);
        assert_eq!(topics_of(&["companies", "c1", "tags"]), [Topic::Companies]);
        assert_eq!(topics_of(&["notes", "n1"]), [Topic::Leads]);
        assert_eq!(topics_of(&["review", "a1", "settle"]), [Topic::Activities]);
        assert_eq!(topics_of(&["me", "settings"]), [Topic::Settings]);
        assert_eq!(topics_of(&["repositories", "r1"]), [Topic::Settings]);
        assert_eq!(topics_of(&["publora", "keys", "k1"]), [Topic::Settings]);
        assert_eq!(
            topics_of(&["publora", "accounts", "a1", "owner"]),
            [Topic::Settings, Topic::Channels, Topic::Advocates]
        );
        assert_eq!(topics_of(&["advocates"]), [Topic::Advocates]);
        assert_eq!(
            topics_of(&["boost-parts", "b1", "cancel"]),
            [Topic::Schedules]
        );
        assert_eq!(
            topics_of(&["publications", "p1", "schedule"]),
            [Topic::Publications, Topic::Schedules]
        );
        assert_eq!(
            topics_of(&["publications", "p1"]),
            [Topic::Publications, Topic::Schedules]
        );
        assert_eq!(
            topics_of(&["publications", "p1", "boost"]),
            [Topic::Publications, Topic::Schedules]
        );
        assert_eq!(
            topics_of(&["publications", "p1", "boost", "comments"]),
            [Topic::Publications, Topic::Schedules]
        );
        assert_eq!(
            topics_of(&["boost-comments", "approve"]),
            [Topic::Publications, Topic::Schedules]
        );
        assert_eq!(
            topics_of(&["publications", "p1", "media"]),
            [Topic::Publications]
        );
        assert_eq!(topics_of(&["advocates", "a1"]), [Topic::Advocates]);
        assert_eq!(topics_of(&["me", "strategy", "draft"]), [Topic::Strategy]);
        assert_eq!(topics_of(&["strategy", "draft"]), [Topic::Strategy]);
        assert_eq!(topics_of(&["chats", "c1", "messages"]), [Topic::Chats]);
        assert_eq!(topics_of(&["messages", "m1", "tool"]), [Topic::Chats]);
        assert_eq!(topics_of(&["content-tags"]), [Topic::ContentTags]);
        assert_eq!(topics_of(&["issues", "i1"]), [Topic::Issues, Topic::Ideas]);
        assert_eq!(
            topics_of(&["issue-comments", "c1"]),
            [Topic::Issues, Topic::Ideas]
        );
        assert_eq!(topics_of(&["ideas", "d1"]), [Topic::Ideas, Topic::Issues]);
        assert_eq!(topics_of(&["issue-labels", "l1"]), [Topic::IssueLabels]);
        assert_eq!(
            topics_of(&["repositories", "r1", "pulls", "118", "diffs"]),
            [Topic::Diffs]
        );
        assert_eq!(topics_of(&["diffs", "d1", "answer"]), [Topic::Diffs]);
        assert_eq!(
            topics_of(&["repositories", "r1", "pulls", "118", "annotations"]),
            [Topic::Annotations]
        );
        assert_eq!(
            topics_of(&["annotations", "a1", "replies"]),
            [Topic::Annotations]
        );
        assert_eq!(
            topics_of(&["annotation-replies", "p1"]),
            [Topic::Annotations]
        );
        assert_eq!(topics_of(&["imports", "i1", "rows"]), [Topic::Everything]);
        assert_eq!(topics_of(&[]), [Topic::Everything]);
    }

    #[test]
    fn writes_and_reads_a_message() {
        let both = [Topic::Schedules, Topic::Publications];
        assert_eq!(message_of(&both), "changed:schedules,publications");
        assert_eq!(
            read_message("changed:schedules,publications"),
            Some(both.to_vec())
        );
        assert_eq!(
            read_message("changed:leads,zebras"),
            Some(vec![Topic::Leads, Topic::Everything]),
            "a topic this build doesn't know"
        );
        assert_eq!(read_message("changed"), Some(vec![Topic::Everything]));
        assert_eq!(read_message("pong"), None);
    }

    #[test]
    fn reads_every_topic_back_from_its_text() {
        for topic in TOPICS {
            assert_eq!(Topic::of(topic.as_str()), Some(topic));
        }
    }
}
