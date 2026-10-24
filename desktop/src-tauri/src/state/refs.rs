//! The actions on the org's refs (docs/content.md, §4.2): what its members save to learn from
//! for their own posts, of three kinds: LinkedIn posts (from a page the extension's panel lists,
//! or a lead's activity), links (their page fetched here and read, its text kept to read again)
//! and texts. Each lives once, here, on `AppState`; the window's commands (commands/refs.rs) and
//! the MCP tools (mcp/refs.rs) are thin wrappers over them.

use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xsocial_core::refs::filled;

use super::{AppState, Error};
use crate::knowledge::{USER_AGENT, signs_in, web_url};
use crate::models::refs::{NewActivityRef, NewLink, NewRefs, NewText, Post, Ref, RefPage};
use crate::remote::refs::RefFilter;
use crate::unfurl::read_link;

/// The most refs a page holds: a screen of them, or what Claude reads at once.
pub const MAX_REFS_PAGE: u32 = 100;

/// The most refs saved at once, of every kind together (api/src/refs.rs).
const MAX_ADDED: usize = 50;

/// How long fetching a link's page may take.
const FETCH_TIMEOUT: Duration = Duration::from_secs(30);

/// The most of a page's bytes read: past them, a page is read as far as they go.
const MAX_FETCHED: usize = 10 * 1024 * 1024;

/// The most characters of a link's page read at once (a part, [`PagePart`]), so a long article
/// is read a part at a time.
pub const MAX_READ: usize = 40_000;

/// Refs to save at once: leads' activities, web addresses to read, and texts, with the content
/// tags to put on them all. In JSON:
///
/// ```json
/// { "activities": [{ "id": "…", "note": "How she opens" }],
///   "links": [{ "url": "https://acme.com/hiring", "note": null }],
///   "texts": [{ "text": "Hire slowly, fire fast.", "url": null, "note": null }],
///   "tagIds": ["…"] }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RefsToAdd {
    /// Leads' activities, by id: a post saved as itself; a comment or a reaction as the post it
    /// was on (a comment its note when none is given).
    #[serde(default)]
    pub activities: Vec<NewActivityRef>,
    /// Web pages, by address: fetched and read, what they name themselves and their text kept.
    #[serde(default)]
    pub links: Vec<LinkToAdd>,
    /// Quotes or thoughts, with where they come from if said.
    #[serde(default)]
    pub texts: Vec<NewText>,
    /// The org's content tags to put on every ref saved, by id (from list_content_tags).
    #[serde(default)]
    pub tag_ids: Vec<String>,
}

/// A web page to save as a ref, by its address.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LinkToAdd {
    /// Its address: "https://acme.com/hiring" ("acme.com/hiring" is read as https).
    pub url: String,
    /// Why it is saved, what to take from it.
    #[serde(default)]
    pub note: Option<String>,
}

/// A part of a link's page, as text: from character `from` on, of `total`, and where the next
/// part starts (`None` after the last).
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PagePart {
    pub text: String,
    pub from: usize,
    pub total: usize,
    pub next: Option<usize>,
}

impl AppState {
    /// Up to `limit` (at most [`MAX_REFS_PAGE`]) of the org's refs that `filter` keeps, the
    /// latest saved first, from the ref `from` on (the previous page's `next`).
    pub async fn refs(
        &self,
        filter: &RefFilter,
        from: Option<&str>,
        limit: u32,
    ) -> Result<RefPage, Error> {
        let limit = limit.clamp(1, MAX_REFS_PAGE);
        self.account.remote()?.refs(filter, from, limit).await
    }

    /// The org's ref `id`.
    pub async fn found_ref(&self, id: &str) -> Result<Ref, Error> {
        self.account
            .remote()?
            .found_ref(id)
            .await?
            .ok_or_else(no_such_ref)
    }

    /// The part of the link `id`'s page from character `from` on, [`MAX_READ`] characters at
    /// most. Refused for a ref with no page kept: a post, a text, a page that couldn't be read.
    pub async fn read_ref(&self, id: &str, from: usize) -> Result<PagePart, Error> {
        let page = self.account.remote()?.ref_page(id).await?.ok_or_else(|| {
            Error(
                "that ref has no page kept: only a link's is, when it could be read; get_ref \
                 gives the rest"
                    .to_string(),
            )
        })?;
        Ok(part_of(&page, from))
    }

    /// Saves a post a LinkedIn page shows as one of the org's refs, a reference for the members'
    /// own posts, from any author; one saved already is brought up to date with what the page
    /// shows now. Its words are trimmed, and a blank one is none. Refused, with why, for a URN
    /// that is not a LinkedIn post's and a time not rounded to a positive unit.
    ///
    /// `urn:li:activity:7517177661505503232` → saved; `7517177661505503232` → refused
    pub async fn save_ref(&self, post: Post) -> Result<Ref, Error> {
        if let Some(problem) = post.problem() {
            return Err(Error(problem));
        }
        let saved = self.account.remote()?.save_ref(&post.tidy()).await?;
        (self.notify)();
        Ok(saved)
    }

    /// Saves `refs` at once: each link's page fetched and read first (one that can't be
    /// reached refuses them all, with why), then all of them, with their tags. The refs saved,
    /// in the order given; one saved already (a post by its URN, a link by its address) is
    /// brought up to date, and keeps its tags.
    pub async fn add_refs(&self, refs: RefsToAdd) -> Result<Vec<Ref>, Error> {
        let asked = refs.activities.len() + refs.links.len() + refs.texts.len();
        if asked == 0 {
            return Err(Error(
                "give the activities, links or texts to save".to_string(),
            ));
        }
        if asked > MAX_ADDED {
            return Err(Error(format!("save at most {MAX_ADDED} refs at once")));
        }
        let remote = self.account.remote()?;
        let mut links = Vec::with_capacity(refs.links.len());
        for link in &refs.links {
            links.push(fetch_link(link).await?);
        }
        let saved = remote
            .add_refs(&NewRefs {
                activities: refs.activities,
                links,
                texts: refs.texts,
                images: Vec::new(),
                tag_ids: refs.tag_ids,
            })
            .await?;
        (self.notify)();
        Ok(saved)
    }

    /// The refs among the posts a page shows, by their URNs, in the page's order; none for posts
    /// never saved. What the extension's panel marks "Saved".
    pub async fn refs_among(&self, urns: &[String]) -> Result<Vec<Ref>, Error> {
        let mut found = self.account.remote()?.refs_among(urns).await?;
        found.sort_by_key(|saved| urns.iter().position(|urn| Some(urn) == saved.urn.as_ref()));
        Ok(found)
    }

    /// Writes the note on a ref, by its id: why it was saved, what to take from it. The note is
    /// trimmed; a blank one, or none, takes it off. Refused, with why, for an unknown id.
    ///
    /// `" Open with a question. "` → "Open with a question."; `"  "` → no note
    pub async fn set_ref_note(&self, id: &str, note: Option<String>) -> Result<Ref, Error> {
        let note = filled(note);
        let noted = self
            .account
            .remote()?
            .set_ref_note(id, note.as_deref())
            .await?
            .ok_or_else(no_such_ref)?;
        (self.notify)();
        Ok(noted)
    }

    /// Gives a ref these content tags, in place of those it had; `[]` takes them all off.
    pub async fn tag_ref(&self, id: &str, tag_ids: &[String]) -> Result<Ref, Error> {
        let tagged = self
            .account
            .remote()?
            .tag_ref(id, tag_ids)
            .await?
            .ok_or_else(no_such_ref)?;
        (self.notify)();
        Ok(tagged)
    }

    /// Forgets a ref, by its id, a link's page with it; false when there was none.
    pub async fn remove_ref(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_ref(id).await?;
        if removed {
            (self.notify)();
        }
        Ok(removed)
    }
}

/// Fetches the page at `link`'s address and reads it into what a link ref keeps (unfurl.rs),
/// with `link`'s note. A page that went to a sign-in is saved by its address alone; one that
/// can't be reached, or answers an error, refuses, with why.
async fn fetch_link(link: &LinkToAdd) -> Result<NewLink, Error> {
    let address = web_url(&link.url).map_err(|error| Error(error.to_string()))?;
    let unreachable = |error: reqwest::Error| Error(format!("could not open {address}: {error}"));
    let client = reqwest::Client::builder()
        .timeout(FETCH_TIMEOUT)
        .user_agent(USER_AGENT)
        .build()
        .map_err(unreachable)?;
    let mut response = client
        .get(address.clone())
        .send()
        .await
        .map_err(unreachable)?;
    let note = filled(link.note.clone());
    if signs_in(response.url()) {
        let bare = read_link(&address, "", &[]);
        return Ok(NewLink { note, ..bare });
    }
    let status = response.status();
    if !status.is_success() {
        return Err(Error(format!("{address} answered {status}")));
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("text/html")
        .to_string();
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(unreachable)? {
        body.extend_from_slice(&chunk);
        if body.len() >= MAX_FETCHED {
            break;
        }
    }
    let read = read_link(&address, &content_type, &body);
    Ok(NewLink { note, ..read })
}

/// The part of `page` from character `from` on, [`MAX_READ`] characters at most.
///
/// | page (characters) | from   | text           | next   |
/// | ----------------- | ------ | -------------- | ------ |
/// | 100,000           | 0      | 0..40,000      | 40,000 |
/// | 100,000           | 80,000 | 80,000..100,000 | none  |
/// | 100,000           | 200,000 | ""            | none   |
fn part_of(page: &str, from: usize) -> PagePart {
    let total = page.chars().count();
    let text: String = page.chars().skip(from).take(MAX_READ).collect();
    let end = from.saturating_add(MAX_READ);
    PagePart {
        text,
        from,
        total,
        next: (end < total).then_some(end),
    }
}

fn no_such_ref() -> Error {
    Error("there is no such ref: list_refs gives the org's".to_string())
}

#[cfg(test)]
mod tests {
    use xsocial_core::refs::{Author, Counts, Kind, Posted};

    use super::*;
    use crate::state::tests::cloud_app;

    #[test]
    fn reads_a_long_page_a_part_at_a_time() {
        let page = "a".repeat(100_000);
        let first = part_of(&page, 0);
        assert_eq!(
            (first.text.len(), first.total, first.next),
            (MAX_READ, 100_000, Some(MAX_READ))
        );
        let last = part_of(&page, 80_000);
        assert_eq!((last.text.len(), last.next), (20_000, None));
        let past = part_of(&page, 200_000);
        assert_eq!((past.text.as_str(), past.next), ("", None));
    }

    // The user saves two posts of a company's page, the panel finds them among the page's posts
    // in its order, the user notes one, clears the note, and removes it: the window is told of
    // each change, the words come trimmed, and a URN that is no post's (an ad's) is refused.
    #[tokio::test]
    async fn saves_finds_and_removes_refs() {
        let (app, refreshed) = cloud_app().await;
        let post = |urn: &str| Post {
            urn: urn.to_string(),
            url: format!("https://www.linkedin.com/feed/update/{urn}/"),
            author: Author {
                name: Some(" Recruitera\n".to_string()),
                url: None,
                picture_url: None,
                headline: Some("  ".to_string()),
            },
            context: None,
            text: Some("Explore Recruitera today!".to_string()),
            media: Vec::new(),
            counts: Counts::default(),
            posted: Some(Posted {
                at: 1_792_000_000_000,
                precision: 86_400_000,
            }),
            page_url: "https://www.linkedin.com/company/recruitera-ai/posts/".to_string(),
        };
        let before = *refreshed.lock().unwrap();

        let first = app.save_ref(post("urn:li:activity:1")).await.unwrap();
        let second = app.save_ref(post("urn:li:ugcPost:2")).await.unwrap();

        assert_eq!(first.kind, Kind::LinkedinPost);
        assert_eq!(first.author.name.as_deref(), Some("Recruitera"));
        assert_eq!(first.author.headline, None);
        let all = app.refs(&RefFilter::default(), None, 50).await.unwrap();
        assert_eq!(all.refs, [second.clone(), first.clone()]);
        let shown =
            ["urn:li:activity:1", "urn:li:activity:9", "urn:li:ugcPost:2"].map(str::to_string);
        assert_eq!(
            app.refs_among(&shown).await.unwrap(),
            [first.clone(), second]
        );
        let noted = app
            .set_ref_note(&first.id, Some(" Open with a question. ".to_string()))
            .await
            .unwrap();
        assert_eq!(noted.note.as_deref(), Some("Open with a question."));
        let cleared = app
            .set_ref_note(&first.id, Some("  ".to_string()))
            .await
            .unwrap();
        assert_eq!(cleared.note, None);
        assert!(
            app.set_ref_note("nope", Some("Hi".to_string()))
                .await
                .is_err()
        );
        assert!(app.remove_ref(&first.id).await.unwrap());
        assert!(!app.remove_ref(&first.id).await.unwrap());
        assert_eq!(*refreshed.lock().unwrap(), before + 5);
        assert!(
            app.save_ref(post("urn:li:inAppPromotion:16342"))
                .await
                .is_err()
        );
        let mut unrounded = post("urn:li:activity:3");
        unrounded.posted = Some(Posted {
            at: 1,
            precision: 0,
        });
        assert!(app.save_ref(unrounded).await.is_err());
    }

    // The user saves a quote with a tag, finds it by a word and by its kind, tags it afresh, and
    // reads it: a text has no page to read, and nothing to save is refused.
    #[tokio::test]
    async fn adds_texts_and_tags_them() {
        let (app, _) = cloud_app().await;
        let remote = app.account.remote().unwrap();
        let hiring = remote.add_content_tag("Hiring").await.unwrap();
        let quotes = remote.add_content_tag("Quotes").await.unwrap();

        let saved = app
            .add_refs(RefsToAdd {
                texts: vec![NewText {
                    text: " Hire slowly, fire fast. ".to_string(),
                    url: None,
                    note: Some("For the hiring series".to_string()),
                }],
                tag_ids: vec![hiring.id.clone()],
                ..RefsToAdd::default()
            })
            .await
            .unwrap();
        let [quote] = saved.as_slice() else {
            panic!("one ref saved: {saved:?}");
        };
        assert_eq!(quote.kind, Kind::Text);
        assert_eq!(quote.text.as_deref(), Some("Hire slowly, fire fast."));
        assert_eq!(quote.tags, std::slice::from_ref(&hiring));

        let texts = RefFilter {
            kind: Some(Kind::Text),
            search: Some("fire".to_string()),
            ..RefFilter::default()
        };
        assert_eq!(app.refs(&texts, None, 50).await.unwrap().refs, saved);
        let retagged = app
            .tag_ref(&quote.id, std::slice::from_ref(&quotes.id))
            .await
            .unwrap();
        assert_eq!(retagged.tags, [quotes]);
        assert!(app.read_ref(&quote.id, 0).await.is_err());
        assert_eq!(app.found_ref(&quote.id).await.unwrap().id, quote.id);
        assert!(app.add_refs(RefsToAdd::default()).await.is_err());
    }
}
