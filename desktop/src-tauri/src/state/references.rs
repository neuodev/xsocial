//! What a message to the agent can reference, as "@" finds it in the message box
//! (packages/ui/src/agent/box.tsx): the org's ideas and its posts, by what they say. Picked, one
//! sits in the text as a chip, kept as a marker (`@[Why we hire slowly](idea:i1)`); as the
//! message is sent, the app reads it as it stands then and keeps that snapshot with the message
//! (state.rs, `send`). The action lives once, here, on `AppState`; the window's command
//! (`search_references` in commands.rs) and the MCP tool (mcp.rs, for the extension's panel) are
//! thin wrappers over it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::Serialize;
use xsocial_core::ideas::Idea;
use xsocial_core::messages::{AttachmentKind, title};
use xsocial_core::publications::{Listed, Status};

use super::{AppState, Error};
use crate::remote::Remote;
use crate::remote::ideas::IdeaFilter;

/// The most of each kind "@" offers: a menu's worth, the best first.
pub const FOUND_EACH: usize = 5;

/// How many pages of the latest posts are read to find posts in: 3 of Publora's 20, the 60
/// latest. Publora can't search their text, so older posts aren't found by it.
const POST_PAGES: usize = 3;

/// How long the latest posts, once read, serve "@" before they are read again: a whole message's
/// typing, its every pause a search, reads Publora once; a post drafted a minute ago is found.
const RECENT_FOR: Duration = Duration::from_secs(60);

/// The org's latest posts as last read, and when.
pub struct RecentPosts {
    posts: Vec<Listed>,
    read_at: Instant,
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
    /// The ideas and posts holding every word of `query`, whatever their case, at most
    /// [`FOUND_EACH`] of each, ideas first: the ideas in the board's order, the posts the latest
    /// made first (of the 60 latest, read at most once a minute: `recent_posts`). For an empty
    /// query, the board's first ideas and the latest posts.
    pub async fn search_references(&self, query: &str) -> Result<Vec<Found>, Error> {
        let remote = self.account.remote()?;
        let (ideas, recent, others) = tokio::try_join!(
            found_ideas(&remote, query),
            self.recent_posts(),
            self.found_others(query)
        )?;
        let posts = recent
            .posts
            .iter()
            .filter(|post| holds(&post.content, query))
            .take(FOUND_EACH)
            .map(post_found);
        // Then the leads, library files, channels, members, settings and strategy (referable.rs).
        Ok(ideas.into_iter().chain(posts).chain(others).collect())
    }

    // The org's latest posts: those read under a minute ago, else read again now. The lock is
    // held across the read, so a search asked meanwhile waits for it and finds them read.
    async fn recent_posts(&self) -> Result<Arc<RecentPosts>, Error> {
        let mut kept = self.recent_posts.lock().await;
        if let Some(recent) = kept.as_ref()
            && recent.read_at.elapsed() < RECENT_FOR
        {
            return Ok(recent.clone());
        }
        let recent = Arc::new(RecentPosts {
            posts: latest_posts(&self.account.remote()?).await?,
            read_at: Instant::now(),
        });
        *kept = Some(recent.clone());
        Ok(recent)
    }
}

// The ideas holding every word of `query`, as the API searches them.
async fn found_ideas(remote: &Remote, query: &str) -> Result<Vec<Found>, Error> {
    let filter = IdeaFilter {
        search: Some(query.trim().to_string()).filter(|words| !words.is_empty()),
        ..IdeaFilter::default()
    };
    let page = remote.ideas(&filter, None, FOUND_EACH as u32).await?;
    Ok(page.ideas.iter().map(idea_found).collect())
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

    #[test]
    fn finds_a_text_by_every_word_whatever_its_case() {
        assert!(holds("Hiring is a team sport.", "team HIRING"));
        assert!(!holds("Hiring is a team sport.", "team play"));
        assert!(holds("anything", "  "));
        assert!(holds("نوظف ببطء", "ببطء"));
    }
}
