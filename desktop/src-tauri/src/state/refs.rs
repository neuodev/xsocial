//! The actions on the org's refs (docs/content.md, §4.2): what its members save to learn from
//! for their own posts, of four kinds: LinkedIn posts (captured by the agent from a page the user
//! sent from Chrome, their pictures copied into the library, or a lead's activity), links (their
//! page fetched here and read, its text kept to read again),
//! texts, and files of any kind, an image, a video, a PDF (one of the library's, one dropped on
//! the window's Refs, or an image the user sent the agent in a chat), with a title, an address
//! and a source the user writes and changes. Each lives once, here, on `AppState`; the window's
//! commands (commands/refs.rs) and the MCP tools (mcp/refs.rs) are thin wrappers over them.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xsocial_core::assets::Purpose;
use xsocial_core::refs::{NewFile, RefChange, filled};

use super::assets::Pasted;
use super::{AppState, Error, Topic};
use crate::knowledge::{USER_AGENT, signs_in, web_url};
use crate::models::refs::{Media, NewActivityRef, NewLink, NewRefs, NewText, Post, Ref, RefPage};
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

/// The most characters of an image's title its file in the library is named after, under the
/// library's 200 for a name, with room for its extension.
const MAX_NAMED: usize = 190;

/// Refs to save at once: LinkedIn posts as a page shows them, leads' activities, web addresses
/// to read, texts and files, with the content tags to put on them all. In JSON:
///
/// ```json
/// { "posts": [{ "post": { "urn": "urn:li:activity:…", "url": "…", "author": { … },
///                         "text": "…", "media": [{ "kind": "image", "url": "…" }], … },
///               "note": "How they open" }],
///   "activities": [{ "id": "…", "note": "How she opens" }],
///   "links": [{ "url": "https://acme.com/hiring", "note": null }],
///   "texts": [{ "text": "Hire slowly, fire fast.", "url": null, "note": null }],
///   "files": [{ "imageId": "…", "title": "Stripe's pricing page", "source": "Stripe's blog" },
///             { "assetId": "…", "title": "Acme's hiring deck" }],
///   "tagIds": ["…"] }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RefsToAdd {
    /// LinkedIn posts of any author, as a page the user sent from Chrome shows them, read with
    /// the page tools; their pictures copied into the library ([`AppState::save_ref`]).
    #[serde(default)]
    pub posts: Vec<PostToAdd>,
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
    /// Files: the library's (an image, a video, a PDF…), or images the user sent in a chat, with
    /// what the user says of them.
    #[serde(default)]
    pub files: Vec<FileToAdd>,
    /// The org's content tags to put on every ref saved, by id (from list_content_tags).
    #[serde(default)]
    pub tag_ids: Vec<String>,
}

/// A LinkedIn post to save as a ref, whole, as a page shows it, with why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PostToAdd {
    /// The post: its URN, link, author, the line above it, text, media, counts, when it was
    /// posted, and the page it was read on.
    pub post: Post,
    /// Why it is saved, what to take from it.
    #[serde(default)]
    pub note: Option<String>,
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

/// A file to save as a ref, by one of two ids (exactly one): a file of the library, of any kind
/// (`assetId`), or an image the user sent with a chat message (`imageId`, as the message names
/// it), which is added to the library first, as someone else's (its purpose `reference`). With
/// what the user says of it, each part optional. One of the library's saved again is the same
/// ref, brought up to date.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileToAdd {
    /// A file of the library, by its id (from list_assets).
    #[serde(default)]
    pub asset_id: Option<String>,
    /// An image the user sent with a chat message, by its id (the message lists them).
    #[serde(default)]
    pub image_id: Option<String>,
    /// What it is: "Stripe's pricing page", "Jane's post on hiring".
    #[serde(default)]
    pub title: Option<String>,
    /// An address it goes with: the post, the blog page, "https://…".
    #[serde(default)]
    pub url: Option<String>,
    /// Where it comes from: "Stripe's blog", "Jane Doe on LinkedIn".
    #[serde(default)]
    pub source: Option<String>,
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
    /// most. Refused for a ref with no page kept: a post, a text, an image, a page that couldn't
    /// be read.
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
    /// own posts, from any author, whole: each of its pictures (a photo, a video's cover) copied
    /// into the org's library first, as someone else's (its purpose `reference`), so the ref
    /// shows them once LinkedIn's links expire ([`Self::with_copies`]); its author's picture is
    /// never copied. One saved already is brought up to date with what the page shows now, and
    /// keeps the copies it has. Its words are trimmed, and a blank one is none. Refused, with
    /// why, for a URN that is not a LinkedIn post's and a time not rounded to a positive unit.
    ///
    /// `urn:li:activity:7517177661505503232` → saved; `7517177661505503232` → refused
    pub async fn save_ref(&self, post: Post) -> Result<Ref, Error> {
        if let Some(problem) = post.problem() {
            return Err(Error(problem));
        }
        let copied = self.with_copies(post.tidy()).await?;
        let saved = self.account.remote()?.save_ref(&copied).await?;
        (self.notify)(&[Topic::Refs]);
        Ok(saved)
    }

    // The post with its pictures as the library's copies: those of the ref it is saved as
    // already, when it has any; else each copied now. A picture that can't be fetched (its link
    // expired) keeps LinkedIn's link alone, and the post is saved all the same.
    async fn with_copies(&self, post: Post) -> Result<Post, Error> {
        let filter = RefFilter {
            urn: Some(post.urn.clone()),
            ..RefFilter::default()
        };
        let kept = self.refs(&filter, None, 1).await?.refs.into_iter().next();
        if let Some(kept) = kept.filter(|kept| has_copies(&kept.media)) {
            return Ok(Post {
                media: kept.media,
                ..post
            });
        }
        let author = author_of(&post);
        let mut media = Vec::with_capacity(post.media.len());
        for (index, shown) in post.media.iter().enumerate() {
            let name = format!("{author}'s post, picture {}", index + 1);
            let note = format!("From {author}'s LinkedIn post: {}", post.url);
            media.push(self.copied(shown.clone(), name, note).await);
        }
        Ok(Post { media, ..post })
    }

    // One picture of a post with its copy in the library, by its link; a document, which has
    // none to fetch, and a picture that can't be fetched, as they are.
    async fn copied(&self, media: Media, name: String, note: String) -> Media {
        let url = match &media {
            Media::Image { url, .. } => Some(url.clone()),
            Media::Video { cover_url, .. } => cover_url.clone(),
            Media::Document { .. } => None,
        };
        let Some(url) = url else {
            return media;
        };
        let Ok(asset) = self
            .add_asset_url(&url, Purpose::Reference, Some(name), Some(note))
            .await
        else {
            return media;
        };
        match media {
            Media::Image { url, alt, .. } => Media::Image {
                url,
                alt,
                asset_id: Some(asset.id),
            },
            Media::Video { cover_url, .. } => Media::Video {
                cover_url,
                asset_id: Some(asset.id),
            },
            document => document,
        }
    }

    /// Saves `refs` at once: each post checked, each link's page fetched and read first (one
    /// that can't be reached refuses them all, with why), each image sent in a chat added to
    /// the library; then each post with its pictures copied into the library
    /// ([`Self::save_ref`]), its note and the tags; then all the rest, with their tags. The refs
    /// saved, the posts first, then the rest in the order given; one saved already (a post by
    /// its URN, a link by its address, a file by its asset) is brought up to date, and keeps
    /// its tags.
    pub async fn add_refs(&self, refs: RefsToAdd) -> Result<Vec<Ref>, Error> {
        // Nothing to save, or more than the API takes at once, is refused before anything is
        // fetched or kept: 30 texts and 21 links → "save at most 50 refs at once".
        let asked = refs.posts.len()
            + refs.activities.len()
            + refs.links.len()
            + refs.texts.len()
            + refs.files.len();
        if asked == 0 {
            return Err(Error(
                "give the posts, activities, links, texts or files to save".to_string(),
            ));
        }
        if asked > MAX_ADDED {
            return Err(Error(format!("save at most {MAX_ADDED} refs at once")));
        }
        if let Some(problem) = refs.posts.iter().find_map(|added| added.post.problem()) {
            return Err(Error(problem));
        }

        // The links are read first, as the likeliest to fail (a site down, an error page), so a
        // refusal comes before any image sent in a chat is added to the library.
        let mut links = Vec::with_capacity(refs.links.len());
        for link in &refs.links {
            links.push(fetch_link(link).await?);
        }
        let mut files = Vec::with_capacity(refs.files.len());
        for file in refs.files {
            files.push(self.library_file(file).await?);
        }

        // The posts, one at a time, each with its copies; a note and the tags put on each.
        let mut saved = Vec::with_capacity(asked);
        for added in refs.posts {
            saved.push(self.saved_post(added, &refs.tag_ids).await?);
        }
        let rest = NewRefs {
            activities: refs.activities,
            links,
            texts: refs.texts,
            files,
            tag_ids: refs.tag_ids,
        };
        if !is_empty(&rest) {
            saved.extend(self.account.remote()?.add_refs(&rest).await?);
        }
        (self.notify)(&[Topic::Refs]);
        Ok(saved)
    }

    // A post saved with its copies, then its note, then the tags, when given.
    async fn saved_post(&self, added: PostToAdd, tag_ids: &[String]) -> Result<Ref, Error> {
        let mut saved = self.save_ref(added.post).await?;
        if let Some(note) = filled(added.note) {
            saved = self.set_ref_note(&saved.id, Some(note)).await?;
        }
        if !tag_ids.is_empty() {
            saved = self.tag_ref(&saved.id, tag_ids).await?;
        }
        Ok(saved)
    }

    /// Saves a file dropped or pasted on the window's Refs, of any kind (an image, a video, a
    /// PDF), as a file ref: the file added to the library as someone else's (its purpose
    /// `reference`), then its ref, which says nothing yet; the user writes its title, address and
    /// source next ([`Self::update_ref`]).
    ///
    /// `pricing.png` → a file ref of an image; `deck.pdf` → a file ref of a PDF
    pub async fn add_file_ref(&self, pasted: Pasted) -> Result<Ref, Error> {
        let asset = self.add_asset_bytes(pasted, Purpose::Reference).await?;
        let file = FileToAdd {
            asset_id: Some(asset.id),
            image_id: None,
            title: None,
            url: None,
            source: None,
            note: None,
        };
        let saved = self
            .add_refs(RefsToAdd {
                files: vec![file],
                ..RefsToAdd::default()
            })
            .await?;
        saved
            .into_iter()
            .next()
            .ok_or_else(|| Error("the file was kept, but no ref was saved for it".to_string()))
    }

    /// Changes what `change` gives of the file ref `id`: its title, the address it goes with,
    /// where it comes from. Each part given replaces what it had, an empty one takes it off, and
    /// one left out keeps it; the API trims them. Refused, with why, for no such ref, or one
    /// that isn't a file's: a post, a link and a text are as they were saved.
    ///
    /// `{ "title": "Stripe pricing", "url": "" }` → that title, no address, its source kept
    pub async fn update_ref(&self, id: &str, change: &RefChange) -> Result<Ref, Error> {
        let changed = self
            .account
            .remote()?
            .change_ref(id, change)
            .await?
            .ok_or_else(|| {
                Error(
                    "there is no such file ref: only a file's title, url and source change; \
                     list_refs gives the org's"
                        .to_string(),
                )
            })?;
        (self.notify)(&[Topic::Refs]);
        Ok(changed)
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
        (self.notify)(&[Topic::Refs]);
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
        (self.notify)(&[Topic::Refs]);
        Ok(tagged)
    }

    /// Forgets a ref, by its id, a link's page with it; false when there was none. A file's file
    /// stays in the library.
    pub async fn remove_ref(&self, id: &str) -> Result<bool, Error> {
        let removed = self.account.remote()?.remove_ref(id).await?;
        if removed {
            (self.notify)(&[Topic::Refs]);
        }
        Ok(removed)
    }

    /// `file` as the API saves it: by its asset in the library, an image sent in a chat added to
    /// it first ([`Self::keep_sent_image`]). Refused for both ids given, or neither.
    async fn library_file(&self, file: FileToAdd) -> Result<NewFile, Error> {
        let asset_id = match (file.asset_id, file.image_id) {
            (Some(asset_id), None) => asset_id,
            (None, Some(image_id)) => {
                self.keep_sent_image(&image_id, file.title.as_deref())
                    .await?
            }
            _ => {
                return Err(Error(
                    "give each file one id: its assetId in the library, or the imageId of an \
                     image sent in the chat"
                        .to_string(),
                ));
            }
        };
        Ok(NewFile {
            asset_id,
            title: file.title,
            url: file.url,
            source: file.source,
            note: file.note,
        })
    }

    /// Adds the image the user sent with a chat message, by its id, to the library as someone
    /// else's (its purpose `reference`), named after `title` when given; the asset's id. Refused
    /// for an id no message has.
    async fn keep_sent_image(&self, image_id: &str, title: Option<&str>) -> Result<String, Error> {
        let sent = self
            .account
            .remote()?
            .image(image_id)
            .await?
            .ok_or_else(|| {
                Error(format!(
                    "no image with id {image_id}: the ids are those of the images the user sent, \
                     as their message lists them"
                ))
            })?;
        let bytes = STANDARD
            .decode(&sent.data)
            .map_err(|_| Error(format!("image {image_id} is not valid base64")))?;
        let pasted = Pasted {
            name: image_name(title, &sent.media_type),
            mime: sent.media_type,
            bytes,
        };
        let asset = self.add_asset_bytes(pasted, Purpose::Reference).await?;
        Ok(asset.id)
    }
}

/// The name in the library of an image sent in a chat: its title (cut to [`MAX_NAMED`]
/// characters), else "Image", and its type's extension.
///
/// | title                       | type         | name                          |
/// | --------------------------- | ------------ | ----------------------------- |
/// | "Stripe's pricing page"     | `image/png`  | "Stripe's pricing page.png"   |
/// | none, or "  "               | `image/jpeg` | "Image.jpg"                   |
/// | "Hiring"                    | `image/webp` | "Hiring.webp"                 |
/// | "Hiring"                    | `image/heic` | "Hiring" (no extension known) |
fn image_name(title: Option<&str>, media_type: &str) -> String {
    let title = title.map(str::trim).filter(|title| !title.is_empty());
    let named: String = title.unwrap_or("Image").chars().take(MAX_NAMED).collect();
    let extension = match media_type {
        "image/png" => ".png",
        "image/jpeg" => ".jpg",
        "image/gif" => ".gif",
        "image/webp" => ".webp",
        _ => "",
    };
    format!("{}{extension}", named.trim_end())
}

/// Fetches the page at `link`'s address and reads it into what a link ref keeps (unfurl.rs),
/// with `link`'s note. A page that went to a sign-in is saved by its address alone; one that
/// can't be reached, or answers an error, refuses, with why.
async fn fetch_link(link: &LinkToAdd) -> Result<NewLink, Error> {
    // The address as the user wrote it, made a web one: "acme.com/hiring" →
    // "https://acme.com/hiring".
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

    // A page behind a sign-in (it sent us to a login page) is kept by its address alone, as
    // what it shows is the login, not the page.
    if signs_in(response.url()) {
        let bare = read_link(&address, "", &[]);
        return Ok(NewLink { note, ..bare });
    }
    let status = response.status();
    if !status.is_success() {
        return Err(Error(format!("{address} answered {status}")));
    }

    // Its body, read as far as MAX_FETCHED (10 MB): a 25 MB page is read for its first 10 MB,
    // its type HTML when it says none.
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
    // Where the next part would start: 0 + 40,000 = 40,000, a next part of a 100,000-character
    // page; 80,000 + 40,000 = 120,000, past its end, so none.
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

// Whether a post's media has any picture copied into the library already.
//
//   [image with assetId a1, document] → true; [image without one] → false; [] → false
fn has_copies(media: &[Media]) -> bool {
    media.iter().any(|media| match media {
        Media::Image { asset_id, .. } | Media::Video { asset_id, .. } => asset_id.is_some(),
        Media::Document { .. } => false,
    })
}

// Who a post is by, to name its pictures' copies after: its author's name, else "a LinkedIn
// member" for a page that named none.
//
//   Recruitera → "Recruitera"; none → "A LinkedIn member"
fn author_of(post: &Post) -> String {
    match &post.author.name {
        Some(name) => name.clone(),
        None => "A LinkedIn member".to_string(),
    }
}

// Whether the refs besides the posts are none at all, so nothing more is sent.
fn is_empty(refs: &NewRefs) -> bool {
    refs.activities.is_empty()
        && refs.links.is_empty()
        && refs.texts.is_empty()
        && refs.files.is_empty()
}

#[cfg(test)]
mod tests {
    use xsocial_core::assets::Kind as AssetKind;
    use xsocial_core::refs::{Author, Counts, Kind, Posted};

    use super::*;
    use crate::images::Sent;
    use crate::models::messages::Role;
    use crate::remote::chats::Said;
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

    #[test]
    fn names_an_image_sent_in_a_chat_after_its_title_and_type() {
        assert_eq!(
            image_name(Some(" Stripe's pricing page "), "image/png"),
            "Stripe's pricing page.png"
        );
        assert_eq!(image_name(None, "image/jpeg"), "Image.jpg");
        assert_eq!(image_name(Some("  "), "image/webp"), "Image.webp");
        assert_eq!(image_name(Some("Hiring"), "image/heic"), "Hiring");
        let long = image_name(Some(&"x".repeat(300)), "image/gif");
        assert_eq!(long.chars().count(), MAX_NAMED + ".gif".len());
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

    // A post captured from a page, with a note: its photo is copied into the library as a
    // reference, a picture whose link no longer works keeps its link alone, and a document has
    // none to copy; captured again, it keeps the copy it has rather than making another.
    #[tokio::test]
    async fn copies_a_captured_posts_pictures_into_the_library() {
        let (app, _) = cloud_app().await;
        let photo = serve_png().await;
        let post = Post {
            urn: "urn:li:activity:7517177661505503232".to_string(),
            url: "https://www.linkedin.com/feed/update/urn:li:activity:7517177661505503232/"
                .to_string(),
            author: Author {
                name: Some("Recruitera".to_string()),
                url: None,
                picture_url: Some("https://media.licdn.com/expired".to_string()),
                headline: None,
            },
            context: None,
            text: Some("Our team, hiring slowly.".to_string()),
            media: vec![
                Media::Image {
                    url: photo,
                    alt: Some("The team".to_string()),
                    asset_id: None,
                },
                Media::Video {
                    cover_url: Some("http://127.0.0.1:9/gone.jpg".to_string()),
                    asset_id: None,
                },
                Media::Document {
                    title: Some("Swipe".to_string()),
                },
            ],
            counts: Counts::default(),
            posted: None,
            page_url: "https://www.linkedin.com/company/recruitera-ai/posts/".to_string(),
        };
        let captured = RefsToAdd {
            posts: vec![PostToAdd {
                post: post.clone(),
                note: Some("How they show the team".to_string()),
            }],
            ..RefsToAdd::default()
        };

        let saved = app.add_refs(captured).await.unwrap();
        let again = app.save_ref(post).await.unwrap();

        let first = saved.first().unwrap();
        assert_eq!(first.note.as_deref(), Some("How they show the team"));
        let Some(Media::Image {
            asset_id: Some(copy),
            ..
        }) = first.media.first()
        else {
            panic!("the photo has no copy: {:?}", first.media);
        };
        assert_eq!(app.asset(copy).await.unwrap().purpose, Purpose::Reference);
        assert!(matches!(
            first.media.get(1),
            Some(Media::Video { asset_id: None, .. })
        ));
        assert_eq!(again.media, first.media);
        let copies = app.assets(&Default::default(), None, 50).await.unwrap();
        assert_eq!(
            copies.assets.len(),
            1,
            "one copy, the author's picture never"
        );
    }

    // A PNG of one pixel, served once at a local address, as LinkedIn serves a post's picture.
    async fn serve_png() -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let png = STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
            .unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = [0_u8; 2048];
            let _ = stream.read(&mut request).await;
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\n\r\n",
                png.len()
            );
            stream.write_all(head.as_bytes()).await.unwrap();
            stream.write_all(&png).await.unwrap();
        });
        format!("http://{address}/team.png")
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

    // The user drops a screenshot and a PDF on Refs and writes what one is, then sends the agent
    // an image in a chat, which saves it with its source: each is a file ref of a file in the
    // library, as someone else's. A file given by both ids, neither, or an unknown one is refused.
    #[tokio::test]
    async fn saves_files_dropped_or_sent_in_a_chat_and_changes_what_they_say() {
        let (app, _) = cloud_app().await;
        let dropped = |name: &str, mime: &str| Pasted {
            name: name.to_string(),
            mime: mime.to_string(),
            bytes: vec![137, 80, 78, 71],
        };

        let shot = app
            .add_file_ref(dropped("pricing.png", "image/png"))
            .await
            .unwrap();
        assert_eq!(shot.kind, Kind::File);
        assert_eq!(shot.title, None);
        assert_eq!(
            shot.file
                .as_ref()
                .map(|file| (file.name.as_str(), file.kind)),
            Some(("pricing.png", AssetKind::Image))
        );
        let deck = app
            .add_file_ref(dropped("deck.pdf", "application/pdf"))
            .await
            .unwrap();
        assert_eq!(
            deck.file.as_ref().map(|file| file.kind),
            Some(AssetKind::File)
        );
        let asset_id = shot.asset_id.clone().unwrap();
        let asset = app.asset(&asset_id).await.unwrap();
        assert_eq!(asset.purpose, Purpose::Reference);
        let titled = app
            .update_ref(
                &shot.id,
                &RefChange {
                    title: Some("Stripe's pricing page".to_string()),
                    url: Some("https://stripe.com/pricing".to_string()),
                    source: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(titled.title.as_deref(), Some("Stripe's pricing page"));
        assert_eq!(titled.url.as_deref(), Some("https://stripe.com/pricing"));

        let remote = app.account.remote().unwrap();
        let chat = remote.start_chat().await.unwrap();
        let said = Said {
            role: Role::User,
            text: "Save this as a ref, it's from Stripe's blog",
            proposal: None,
            page: None,
            images: &[Sent {
                media_type: "image/png".to_string(),
                data: STANDARD.encode([137, 80, 78, 71]),
            }],
            files: &[],
            attachments: &[],
            compacted: None,
        };
        let message = remote.say(&chat.id, &said).await.unwrap();
        let image_id = message.images.first().unwrap().id.clone();
        let sent = |asset_id: Option<String>, image_id: Option<String>| FileToAdd {
            asset_id,
            image_id,
            title: Some("Stripe's blog header".to_string()),
            url: None,
            source: Some("Stripe's blog".to_string()),
            note: None,
        };
        let saved = app
            .add_refs(RefsToAdd {
                files: vec![sent(None, Some(image_id.clone()))],
                ..RefsToAdd::default()
            })
            .await
            .unwrap();
        let [kept] = saved.as_slice() else {
            panic!("one ref saved: {saved:?}");
        };
        assert_eq!(kept.source.as_deref(), Some("Stripe's blog"));
        let kept_asset = app.asset(kept.asset_id.as_deref().unwrap()).await.unwrap();
        assert_eq!(kept_asset.name, "Stripe's blog header.png");

        for refused in [
            sent(Some(asset_id), Some(image_id)),
            sent(None, None),
            sent(None, Some("missing".to_string())),
        ] {
            let files = vec![refused];
            let asked = RefsToAdd {
                files,
                ..RefsToAdd::default()
            };
            assert!(app.add_refs(asked).await.is_err());
        }
        assert!(
            app.update_ref(&chat.id, &RefChange::default())
                .await
                .is_err()
        );
    }
}
