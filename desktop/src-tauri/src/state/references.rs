//! What a message to the agent can reference, as "@" finds it in the message box
//! (packages/ui/src/agent/box.tsx): the org's ideas and its posts, by what they say, and the rest
//! (its leads, library files, channels, members, the user's settings, the strategy:
//! state/referable.rs). Picked, one sits in the text as a chip, kept as a marker
//! (`@[Why we hire slowly](idea:i1)`); as the message is sent, the app reads it as it stands then
//! and keeps that snapshot with the message (state.rs, `send`). The action lives once, here, on
//! `AppState`; the window's command (`search_references` in commands.rs) and the MCP tool
//! (mcp.rs, for the extension's panel) are thin wrappers over it.
//!
//! "@" searches everywhere, or in one kind when what was typed starts with its name
//! (packages/ui/src/agent/choices.ts reads it): one search, and more of that kind, a page at a
//! time, the menu asking for the next as it scrolls near its end.
//!
//!   "@hiring"       → every kind: 5 ideas, 5 posts, 3 leads, 3 files, … holding "hiring"
//!   "@leads jane"   → only leads: the 10 first holding "jane", and where the next 10 start
//!   "@settings"     → only settings: all five

use futures_util::future::join_all;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;
use xsocial_core::channels::Channel;
use xsocial_core::ideas::Idea;
use xsocial_core::messages::{AttachmentKind, title};
use xsocial_core::publications::{Listed, Status};

use super::recent::Recent;
use super::referable::OTHERS_EACH;
use super::{AppState, Error};
use crate::cloud::{Member, User};
use crate::remote::Remote;
use crate::remote::ideas::IdeaFilter;

/// The most ideas, and the most posts, "@" offers searching everywhere: a menu's worth, the
/// best first.
pub const FOUND_EACH: usize = 5;

/// How many of its kind a page holds searching in one kind ("@leads jane").
pub const IN_ONE_KIND: usize = 10;

/// How many pages of the latest posts are read to find posts in: 3 of Publora's 20, the 60
/// latest. Publora can't search their text, so older posts aren't found by it.
const POST_PAGES: usize = 3;

/// Every kind "@" searches, in the menu's order.
const EVERY_KIND: [AttachmentKind; 8] = [
    AttachmentKind::Idea,
    AttachmentKind::Publication,
    AttachmentKind::Lead,
    AttachmentKind::Asset,
    AttachmentKind::Channel,
    AttachmentKind::Member,
    AttachmentKind::Setting,
    AttachmentKind::Strategy,
];

/// What "@" searches in that is slow to read, each kept a minute once read (state/recent.rs):
/// the org's latest posts, its channels, its members, its strategy and the user's own as JSON,
/// and who the user is (to tell their strategy from the other members').
#[derive(Default)]
pub struct Searched {
    pub(super) posts: Recent<Vec<Listed>>,
    pub(super) channels: Recent<Vec<Channel>>,
    pub(super) members: Recent<Vec<Member>>,
    pub(super) strategy: Recent<Value>,
    pub(super) own_strategy: Recent<Value>,
    pub(super) me: Recent<User>,
}

/// A page of what "@" found, and where the next starts (`next`, to pass back as `from`): an id
/// of the kind searched in, or its API's cursor; null after the last, and searching everywhere,
/// which is one page. In JSON:
///
/// ```json
/// { "found": [{ "kind": "lead", "id": "l1", "title": "Jane Doe", "detail": "Founder" }], "next": "l11" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ReferencePage {
    pub found: Vec<Found>,
    pub next: Option<String>,
}

impl ReferencePage {
    /// A page that is the last.
    fn last(found: Vec<Found>) -> Self {
        Self { found, next: None }
    }
}

/// Something a message can reference, as "@" offers it: what it is, its id (to read it with as
/// the message is sent), what its chip says, and a line saying more, if any. In JSON:
///
/// ```json
/// { "kind": "idea", "id": "530e9c90-…", "title": "Why we hire slowly", "detail": "Hiring" }
/// { "kind": "publication", "id": "507f…", "title": "Hiring is a team sport.", "detail": "Draft" }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub kind: AttachmentKind,
    pub id: String,
    /// Its first line with words, at most 60 characters: "Why we hire slowly".
    pub title: String,
    /// An idea's tags ("Hiring, Culture"), a post's status ("Scheduled"); null for an idea with
    /// no tags.
    pub detail: Option<String>,
}

impl AppState {
    /// What holds every word of `query`, whatever their case: of `kind` only, a page of
    /// [`IN_ONE_KIND`] from `from` (the `next` of the page before; the first page for none); or,
    /// for no kind, of every kind, in the menu's order, as one page (`found_anywhere`). For an
    /// empty query, the first of each (the board's first ideas, the latest posts, …).
    pub async fn search_references(
        &self,
        query: &str,
        kind: Option<AttachmentKind>,
        from: Option<&str>,
    ) -> Result<ReferencePage, Error> {
        let words = query.trim();
        match kind {
            Some(kind) => self.found_of(kind, words, from, IN_ONE_KIND).await,
            None => Ok(ReferencePage::last(self.found_anywhere(words).await?)),
        }
    }

    // Every kind's at once, in the menu's order: ideas and posts, [`FOUND_EACH`] of each, and,
    // once a word is typed, [`OTHERS_EACH`] of each other kind. A kind that could not be searched
    // (Publora down: no posts or channels) is left out, the rest still offered; only when every
    // kind failed is the search refused, saying why the first did.
    //
    //   "" → ideas and posts only; "jane" → all eight kinds
    async fn found_anywhere(&self, words: &str) -> Result<Vec<Found>, Error> {
        let kinds: &[AttachmentKind] = if words.is_empty() {
            &EVERY_KIND[..2]
        } else {
            &EVERY_KIND
        };
        let searches = kinds
            .iter()
            .map(|&kind| self.found_of(kind, words, None, most_anywhere(kind)));
        let results = join_all(searches).await;

        let all_failed = results.iter().all(Result::is_err);
        let mut found = Vec::new();
        for result in results {
            match result {
                Ok(page) => found.extend(page.found),
                Err(error) if all_failed => return Err(error),
                Err(error) => eprintln!("\"@\" left out a kind it could not search: {error}"),
            }
        }
        Ok(found)
    }

    /// A page of what of `kind` holds every word of `words`, at most `most` from `from` (the
    /// first page for none), the best first; the first of that kind for no words. Ideas, leads
    /// and library files are paged by their own cursors; the rest, short lists read whole, by the
    /// id of the one a page starts at (`paged`).
    pub(super) async fn found_of(
        &self,
        kind: AttachmentKind,
        words: &str,
        from: Option<&str>,
        most: usize,
    ) -> Result<ReferencePage, Error> {
        match kind {
            AttachmentKind::Idea => found_ideas(&self.account.remote()?, words, from, most).await,
            AttachmentKind::Lead => self.found_leads(words, from, most).await,
            AttachmentKind::Asset => self.found_assets(words, from, most).await,
            AttachmentKind::Publication => Ok(paged(self.found_posts(words).await?, from, most)),
            AttachmentKind::Channel => Ok(paged(self.found_channels(words).await?, from, most)),
            AttachmentKind::Member => Ok(paged(self.found_members(words).await?, from, most)),
            AttachmentKind::Setting => {
                Ok(paged(super::referable::settings_found(words), from, most))
            }
            AttachmentKind::Strategy => Ok(paged(self.found_strategy(words).await?, from, most)),
        }
    }

    // The posts holding the words, the latest made first, of the 60 latest (read at most once a
    // minute: state/recent.rs).
    async fn found_posts(&self, words: &str) -> Result<Vec<Found>, Error> {
        let remote = self.account.remote()?;
        let recent = self.recent.posts.get(|| latest_posts(&remote)).await?;
        Ok(recent
            .iter()
            .filter(|post| holds(&post.content, words))
            .map(post_found)
            .collect())
    }
}

/// A page of `found`, a short list found whole: at most `most` from the one whose id is `from`
/// (from the first for none), and the id of the one after the page as `next`. A `from` no longer
/// in the list (gone since the page before) ends the list.
///
/// | found          | from | most | page   | next |
/// | -------------- | ---- | ---- | ------ | ---- |
/// | a b c d e      | none | 2    | a b    | c    |
/// | a b c d e      | c    | 2    | c d    | e    |
/// | a b c d e      | e    | 2    | e      | none |
/// | a b c d e      | x    | 2    | none   | none |
pub fn paged(found: Vec<Found>, from: Option<&str>, most: usize) -> ReferencePage {
    let start = match from {
        None => 0,
        Some(id) => found
            .iter()
            .position(|one| one.id == id)
            .unwrap_or(found.len()),
    };
    let mut rest = found.into_iter().skip(start);
    let page: Vec<Found> = rest.by_ref().take(most).collect();
    ReferencePage {
        found: page,
        next: rest.next().map(|after| after.id),
    }
}

/// How many of `kind` "@" offers searching everywhere: [`FOUND_EACH`] ideas and posts, what was
/// asked for most; [`OTHERS_EACH`] of the rest.
fn most_anywhere(kind: AttachmentKind) -> usize {
    match kind {
        AttachmentKind::Idea | AttachmentKind::Publication => FOUND_EACH,
        _ => OTHERS_EACH,
    }
}

// A page of the ideas holding every word of `words`, as the API searches and pages them; the
// board's first for none.
async fn found_ideas(
    remote: &Remote,
    words: &str,
    from: Option<&str>,
    most: usize,
) -> Result<ReferencePage, Error> {
    let filter = IdeaFilter {
        search: Some(words.to_string()).filter(|words| !words.is_empty()),
        ..IdeaFilter::default()
    };
    let page = remote.ideas(&filter, from, most as u32).await?;
    Ok(ReferencePage {
        found: page.ideas.iter().map(idea_found).collect(),
        next: page.next,
    })
}

// The org's latest posts, the latest made first: [`POST_PAGES`] pages, one after another, or
// fewer when there are no more.
async fn latest_posts(remote: &Remote) -> Result<Vec<Listed>, Error> {
    let mut posts: Vec<Listed> = Vec::new();
    let mut from: Option<String> = None;
    for _ in 0..POST_PAGES {
        let page = remote.publications(None, None, from.as_deref()).await?;
        posts.extend(page.publications);
        from = page.next;
        if from.is_none() {
            break;
        }
    }
    Ok(posts)
}

/// An idea as "@" offers it: its first line read as plain text, its tags.
///
/// | body                                  | tags             | title                | detail             |
/// | ------------------------------------- | ---------------- | -------------------- | ------------------ |
/// | `# Why we hire slowly\n…`             | Hiring, Culture  | `Why we hire slowly` | `Hiring, Culture`  |
/// | `![team.png](asset:a1)`               | none             | `Untitled idea`      | none               |
pub fn idea_found(idea: &Idea) -> Found {
    let tags: Vec<&str> = idea.tags.iter().map(|tag| tag.name.as_str()).collect();
    Found {
        kind: AttachmentKind::Idea,
        id: idea.id.clone(),
        title: titled(&plain(&idea.body), "Untitled idea"),
        detail: Some(tags.join(", ")).filter(|joined| !joined.is_empty()),
    }
}

/// A post as "@" offers it: its first line, and where it stands.
///
/// | content                          | status    | title                      | detail      |
/// | -------------------------------- | --------- | -------------------------- | ----------- |
/// | `Hiring is a team sport.\n\nAnd` | scheduled | `Hiring is a team sport.`  | `Scheduled` |
/// | `` (only a video)                | draft     | `Untitled post`            | `Draft`     |
pub fn post_found(post: &Listed) -> Found {
    Found {
        kind: AttachmentKind::Publication,
        id: post.id.clone(),
        title: titled(&post.content, "Untitled post"),
        detail: Some(status_word(post.status).to_string()),
    }
}

/// A text's chip title (core's `messages::title`: its first line, cut at 60 characters), or
/// `untitled` for a text with no words.
fn titled(text: &str, untitled: &str) -> String {
    let line = title(text);
    if line.is_empty() {
        return untitled.to_string();
    }
    line
}

/// Where a post stands, in a word.
fn status_word(status: Status) -> &'static str {
    match status {
        Status::Draft => "Draft",
        Status::Scheduled => "Scheduled",
        Status::Pending | Status::Processing => "Going out",
        Status::Published => "Published",
        Status::PartiallyPublished => "Partly published",
        Status::Failed => "Failed",
    }
}

/// Whether `text` holds every word of `query`, whatever their case; any text for no words.
///
/// | text                       | query         | holds |
/// | -------------------------- | ------------- | ----- |
/// | `Hiring is a team sport.`  | `team HIRING` | yes   |
/// | `Hiring is a team sport.`  | `team play`   | no    |
/// | anything                   | ``            | yes   |
pub fn holds(text: &str, query: &str) -> bool {
    let text = text.to_lowercase();
    query
        .split_whitespace()
        .all(|word| text.contains(&word.to_lowercase()))
}

/// Markdown read as plain lines: the library's files it embeds left out (`![team.png](asset:a1)`,
/// `[deck.pdf](asset:b2)`), each line's heading, list or quote mark and bold stars too.
///
///   "# Why we hire\n![team.png](asset:a1)\n- **slowly**" → "Why we hire\n\nslowly"
pub fn plain(markdown: &str) -> String {
    markdown
        .lines()
        .map(|line| unmarked(&without_embeds(line)).replace("**", ""))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A line with each of the library's files it embeds taken out: an "[", its name, "](asset:",
/// its id, ")", with a "!" before it for an image.
///
///   "Hi ![team.png](asset:a1) there" → "Hi  there"
///   "[deck.pdf](asset:b2)"           → ""
///   "see [the site](https://x.com)"  → as it is: not the library's
fn without_embeds(line: &str) -> String {
    let mut kept = line.to_string();
    while let Some(link) = kept.find("](asset:") {
        let Some(open) = kept[..link].rfind('[') else {
            break;
        };
        let Some(close) = kept[link..].find(')') else {
            break;
        };
        // An image's "!" before its "[" goes with it.
        let start = if kept[..open].ends_with('!') {
            open - 1
        } else {
            open
        };
        kept.replace_range(start..link + close + 1, "");
    }
    kept
}

/// A line without the mark it starts with: a heading's "#"s, a list's "-", "*", "+" or "1.", a
/// quote's ">", each with the spaces after it.
///
///   "## Why" → "Why"; "- slowly" → "slowly"; "12. first" → "first"; "> said" → "said";
///   "#hashtag" → "#hashtag" (no space: not a heading)
fn unmarked(line: &str) -> &str {
    let trimmed = line.trim_start();
    let Some((mark, rest)) = trimmed.split_once(' ') else {
        return line;
    };
    let heading = !mark.is_empty() && mark.len() <= 6 && mark.chars().all(|each| each == '#');
    let bullet = matches!(mark, "-" | "*" | "+" | ">");
    let numbered = mark.strip_suffix('.').is_some_and(|number| {
        !number.is_empty() && number.chars().all(|each| each.is_ascii_digit())
    });
    if heading || bullet || numbered {
        return rest.trim_start();
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use xsocial_core::ideas::ContentTag;

    // An idea is offered by its first line as plain text, with its tags; one of only an image
    // as untitled.
    #[test]
    fn offers_an_idea_by_its_first_line_and_tags() {
        let tag = |name: &str| ContentTag {
            id: name.to_string(),
            name: name.to_string(),
            created_at: 0,
        };
        let idea = |body: &str, tags: Vec<ContentTag>| Idea {
            id: "i1".to_string(),
            group_id: "g".to_string(),
            position: 0,
            body: body.to_string(),
            created_by: "jane".to_string(),
            tags,
            ref_ids: Vec::new(),
            issues: Vec::new(),
            created_at: 0,
            updated_at: 0,
        };

        let found = idea_found(&idea(
            "# Why we hire slowly\n- because",
            vec![tag("Hiring")],
        ));
        let picture = idea_found(&idea("![team.png](asset:a1)", Vec::new()));

        assert_eq!(found.title, "Why we hire slowly");
        assert_eq!(found.detail.as_deref(), Some("Hiring"));
        assert_eq!(picture.title, "Untitled idea");
        assert_eq!(picture.detail, None);
    }

    #[test]
    fn reads_markdown_as_plain_lines() {
        assert_eq!(
            plain("# Why we hire\n![team.png](asset:a1)\n- **slowly**\n12. first\n> said"),
            "Why we hire\n\nslowly\nfirst\nsaid"
        );
        assert_eq!(
            plain("Hi ![a](asset:a1) and [deck.pdf](asset:b2) there"),
            "Hi  and  there"
        );
        assert_eq!(
            plain("#hashtag, see [the site](https://x.com)"),
            "#hashtag, see [the site](https://x.com)"
        );
    }

    // A short list found whole is paged by the id of the one a page starts at; a page starting
    // at one gone since ends the list.
    #[test]
    fn pages_a_short_list_by_the_id_it_starts_at() {
        let found: Vec<Found> = ["a", "b", "c", "d", "e"]
            .iter()
            .map(|id| Found {
                kind: AttachmentKind::Channel,
                id: id.to_string(),
                title: id.to_string(),
                detail: None,
            })
            .collect();
        let ids = |page: &ReferencePage| -> Vec<String> {
            page.found.iter().map(|one| one.id.clone()).collect()
        };

        let first = paged(found.clone(), None, 2);
        let middle = paged(found.clone(), Some("c"), 2);
        let last = paged(found.clone(), Some("e"), 2);
        let gone = paged(found, Some("x"), 2);

        assert_eq!(
            (ids(&first), first.next.as_deref()),
            (vec!["a".into(), "b".into()], Some("c"))
        );
        assert_eq!(
            (ids(&middle), middle.next.as_deref()),
            (vec!["c".into(), "d".into()], Some("e"))
        );
        assert_eq!((ids(&last), last.next), (vec!["e".into()], None));
        assert_eq!((ids(&gone), gone.next), (Vec::<String>::new(), None));
    }

    #[test]
    fn finds_a_text_by_every_word_whatever_its_case() {
        assert!(holds("Hiring is a team sport.", "team HIRING"));
        assert!(!holds("Hiring is a team sport.", "team play"));
        assert!(holds("anything", "  "));
        assert!(holds("نوظف ببطء", "ببطء"));
    }
}
