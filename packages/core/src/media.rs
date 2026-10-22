//! What a post shows besides its text: its photos, a video's cover, a document's pages, and the
//! card of what it links to (an article, a job). Read from an activity's Apify item: by the
//! desktop when it reads an activity (its `activities.raw`), and by the API once, as a scrape
//! stores it, keeping the result with the activity (its `activities.media`).
//!
//! The posts actor gives them in these fields of a post, and the same ones in the `post` of a
//! comment or reaction (the post it was on), and in the `repost` of a post that quotes another:
//!
//! | field        | shape (trimmed)                                                         | read as             |
//! | ------------ | ----------------------------------------------------------------------- | ------------------- |
//! | `postImages` | `[{ "url": "…", "width": 1280, "height": 1706 }]`                       | photos              |
//! | `postVideo`  | `{ "thumbnailUrl": "…", "videoUrl": "…" }`                              | a video's cover     |
//! | `document`   | `{ "title": "CV", "coverPages": [{ "imageUrls": ["…", "…"] }] }`        | pages, and a card   |
//! | `article`    | `{ "title": "…", "subtitle": "youtube.com", "link": "…", "image": {…} }` | a card              |
//! | `job`        | `{ "title": "Devops Engineer", "subtitle": "Job by eyouth", "location": "Cairo", "linkedinUrl": "…", "logoUrl": "…" }` | a card |
//!
//! Each field is read on its own, so one in an unexpected shape loses only itself. LinkedIn's
//! image links are signed and stop working after a few weeks (`?e=1793232000`, in seconds), so
//! an image whose link has expired is left out ([`fresh`]): neither the window nor Claude can
//! open it. Kept, they are left out as they are read ([`Media::fresh`]).

use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::activities::Kind;

/// What a post shows besides its text. Empty for a post of text alone. Read back from JSON as
/// written, so the API keeps it as JSON.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    /// Its pictures in the order LinkedIn shows them: the photos, a video's cover, a document's
    /// first pages; then those of the post it quotes, if it quotes one.
    pub images: Vec<Image>,
    /// The card of what it links to or attaches, if any: the first of its article, job or
    /// document, else the quoted post's.
    pub card: Option<Card>,
}

/// One picture of a post.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Image {
    pub kind: ImageKind,
    /// LinkedIn's link to it, signed: it stops working after a few weeks.
    pub url: String,
    /// Its size in pixels, when the actor gives it.
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// What a picture is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ImageKind {
    /// A photo posted with the post.
    Photo,
    /// The cover of a video: the video itself is not read.
    Video,
    /// A page of an attached document (a PDF carousel).
    Page,
}

/// What a post links to or attaches, as LinkedIn shows it in a card under the text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub kind: CardKind,
    /// "Physical AI explained | URCA", "Devops Engineer", "Ramez Khalifa - CV".
    pub title: String,
    /// The line under it: the site ("youtube.com"), or, for a job, who hires and where
    /// ("Job by eyouth · Cairo, Egypt (Hybrid)").
    pub subtitle: Option<String>,
    /// Where it opens; `None` for a document, which opens on the post.
    pub url: Option<String>,
    /// Its picture: an article's preview, a job's company logo.
    pub image: Option<String>,
}

impl Media {
    /// Every image to look at, in order: the pictures, then the card's (an article's preview, a
    /// job's logo). E.g. a post with two photos and a link: `[photo 1, photo 2, preview]`.
    pub fn image_urls(&self) -> impl Iterator<Item = &str> {
        let card = self.card.as_ref().and_then(|card| card.image.as_deref());
        self.images
            .iter()
            .map(|image| image.url.as_str())
            .chain(card)
    }

    /// Without the images whose links have expired by `now` (milliseconds): what the window
    /// and Claude can still open. The card stays, its picture only while its link works.
    pub fn fresh(mut self, now: i64) -> Media {
        self.images.retain(|image| fresh(&image.url, now));
        if let Some(card) = &mut self.card {
            card.image = card.image.take().filter(|url| fresh(url, now));
        }
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum CardKind {
    Article,
    Job,
    Document,
}

/// The media of an activity's post, from its stored Apify item, without the images whose links
/// have expired by `now` (milliseconds): [`of_item`], then [`Media::fresh`].
pub fn read(raw: &str, kind: Kind, now: i64) -> Media {
    let Ok(item) = serde_json::from_str::<Value>(raw) else {
        return Media::default();
    };
    of_item(&item, kind).fresh(now)
}

/// The media of an activity's post, from its Apify item, every image whatever its link's age:
/// a post's own, or, for a comment or reaction, the post it was on. A repost's item is the
/// original post's, so its media are the original's.
///
/// | activity | read from            | e.g.                                        |
/// | -------- | -------------------- | ------------------------------------------- |
/// | post     | the item             | a job shared alone: no images, a job card   |
/// | comment  | the item's `post`    | the photo of the post they commented on     |
/// | anything | an item not JSON     | no media                                    |
pub fn of_item(item: &Value, kind: Kind) -> Media {
    let post = match kind {
        Kind::Post => item,
        Kind::Comment | Kind::Reaction => &item["post"],
    };
    let mut media = of_post(post);
    if let Some(quoted) = post.get("repost").filter(|quoted| quoted.is_object()) {
        let theirs = of_post(quoted);
        media.images.extend(theirs.images);
        media.card = media.card.or(theirs.card);
    }
    media
}

// The fields we read, as the actor names them; serde ignores the many others.

#[derive(Deserialize)]
struct Picture {
    url: String,
    width: Option<u32>,
    height: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Video {
    thumbnail_url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Document {
    title: Option<String>,
    #[serde(default)]
    cover_pages: Vec<CoverPage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CoverPage {
    width: Option<u32>,
    height: Option<u32>,
    #[serde(default)]
    image_urls: Vec<String>,
}

#[derive(Deserialize)]
struct Article {
    title: Option<String>,
    subtitle: Option<String>,
    link: Option<String>,
    image: Option<Picture>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Job {
    title: String,
    subtitle: Option<String>,
    location: Option<String>,
    linkedin_url: Option<String>,
    logo_url: Option<String>,
}

// One field of a post, read into its type; `None` when it is absent, null, or not that shape.
fn field<T: DeserializeOwned>(post: &Value, name: &str) -> Option<T> {
    T::deserialize(post.get(name)?).ok()
}

// A post's own media, whatever their links' age.
fn of_post(post: &Value) -> Media {
    let photos = field::<Vec<Picture>>(post, "postImages")
        .unwrap_or_default()
        .into_iter()
        .map(|picture| image(ImageKind::Photo, picture));
    let video = field::<Video>(post, "postVideo").map(|video| Image {
        kind: ImageKind::Video,
        url: video.thumbnail_url,
        width: None,
        height: None,
    });
    let document = field::<Document>(post, "document");
    let pages = document
        .iter()
        .flat_map(|document| &document.cover_pages)
        .flat_map(|page| {
            page.image_urls.iter().map(|url| Image {
                kind: ImageKind::Page,
                url: url.clone(),
                width: page.width,
                height: page.height,
            })
        })
        .collect::<Vec<_>>();
    let card = field::<Article>(post, "article")
        .and_then(article)
        .or_else(|| field::<Job>(post, "job").map(job))
        .or_else(|| document.and_then(document_card));
    Media {
        images: photos.chain(video).chain(pages).collect(),
        card,
    }
}

fn image(kind: ImageKind, picture: Picture) -> Image {
    Image {
        kind,
        url: picture.url,
        width: picture.width,
        height: picture.height,
    }
}

// An article's card; `None` without a title, as there is nothing to show.
fn article(article: Article) -> Option<Card> {
    Some(Card {
        kind: CardKind::Article,
        title: article.title.filter(|title| !title.trim().is_empty())?,
        subtitle: article.subtitle,
        url: article.link,
        image: article.image.map(|image| image.url),
    })
}

// A job's card, who hires and where on one line:
//
// | subtitle        | location                 | card's subtitle                           |
// | --------------- | ------------------------ | ----------------------------------------- |
// | "Job by eyouth" | "Cairo, Egypt (Hybrid)"  | "Job by eyouth · Cairo, Egypt (Hybrid)"   |
// | "Job by eyouth" | none                     | "Job by eyouth"                           |
// | none            | none                     | none                                      |
fn job(job: Job) -> Card {
    let parts: Vec<String> = [job.subtitle, job.location].into_iter().flatten().collect();
    Card {
        kind: CardKind::Job,
        title: job.title,
        subtitle: (!parts.is_empty()).then(|| parts.join(" · ")),
        url: job.linkedin_url,
        image: job.logo_url,
    }
}

// A document's card, its title alone; `None` without one, its pages being enough.
fn document_card(document: Document) -> Option<Card> {
    Some(Card {
        kind: CardKind::Document,
        title: document.title.filter(|title| !title.trim().is_empty())?,
        subtitle: None,
        url: None,
        image: None,
    })
}

/// Whether a LinkedIn image link still works at `now` (milliseconds): until the time in its
/// `e` parameter, in seconds. A link without one, or not a link, is taken to work.
///
/// | link                              | now                  | fresh |
/// | --------------------------------- | -------------------- | ----- |
/// | `…/image?e=1793232000&v=beta`     | 1,793,231,999,000 ms | yes   |
/// | `…/image?e=1793232000&v=beta`     | 1,793,232,000,000 ms | no    |
/// | `…/image` (no `e`)                | any                  | yes   |
pub fn fresh(link: &str, now: i64) -> bool {
    let Ok(url) = url::Url::parse(link) else {
        return true;
    };
    let expires = url
        .query_pairs()
        .find(|(name, _)| name == "e")
        .and_then(|(_, value)| value.parse::<i64>().ok());
    match expires {
        Some(seconds) => now < seconds.saturating_mul(1000),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // 2026-10-13, before every link below expires (1793232000 is 2026-10-29).
    const NOW: i64 = 1_791_900_000_000;
    const PHOTO: &str =
        "https://media.licdn.com/dms/image/v2/a/feedshare-shrink_1280/0?e=1793232000&v=beta";
    const COVER: &str =
        "https://media.licdn.com/dms/image/v2/b/videocover-high/0?e=1793232000&v=beta";

    fn read_post(item: &Value) -> Media {
        read(&item.to_string(), Kind::Post, NOW)
    }

    #[test]
    fn reads_a_posts_photos_and_its_videos_cover_in_order() {
        let item = json!({
            "postImages": [{ "url": PHOTO, "width": 1280, "height": 1706 }],
            "postVideo": { "thumbnailUrl": COVER, "videoUrl": "https://dms.licdn.com/playlist/x" },
        });

        let media = read_post(&item);

        assert_eq!(
            media.images,
            [
                Image {
                    kind: ImageKind::Photo,
                    url: PHOTO.to_string(),
                    width: Some(1280),
                    height: Some(1706),
                },
                Image {
                    kind: ImageKind::Video,
                    url: COVER.to_string(),
                    width: None,
                    height: None,
                },
            ]
        );
        assert_eq!(media.card, None);
    }

    // As the actor returned Nourhan Elbaz's post: a job shared with no text and no images.
    #[test]
    fn reads_a_shared_job_as_its_card() {
        let item = json!({
            "content": null,
            "postImages": [],
            "job": {
                "title": "Devops Engineer",
                "linkedinUrl": "https://www.linkedin.com/jobs/view/4475698789/",
                "location": "Cairo, Cairo, Egypt (Hybrid)",
                "subtitle": "Job by eyouth",
                "logoUrl": PHOTO,
            },
        });

        let media = read_post(&item);

        assert!(media.images.is_empty());
        assert_eq!(
            media.card,
            Some(Card {
                kind: CardKind::Job,
                title: "Devops Engineer".to_string(),
                subtitle: Some("Job by eyouth · Cairo, Cairo, Egypt (Hybrid)".to_string()),
                url: Some("https://www.linkedin.com/jobs/view/4475698789/".to_string()),
                image: Some(PHOTO.to_string()),
            })
        );
    }

    #[test]
    fn reads_an_articles_card_and_a_documents_pages() {
        let article = json!({ "article": {
            "title": "Tech Recruitment Masterclass", "subtitle": "ahmed-abdellatif.com",
            "link": "https://ahmed-abdellatif.com/workshop", "description": null,
            "image": { "url": PHOTO, "width": 800, "height": 800 },
        } });
        let document = json!({ "document": {
            "title": "Ramez Khalifa - CV", "totalPageCount": 2,
            "coverPages": [{ "width": 1364, "height": 1929, "imageUrls": [PHOTO, COVER] }],
        } });

        let card = read_post(&article).card.unwrap();
        let pages = read_post(&document);

        assert_eq!(card.kind, CardKind::Article);
        assert_eq!(card.subtitle.as_deref(), Some("ahmed-abdellatif.com"));
        assert_eq!(card.image.as_deref(), Some(PHOTO));
        let with_pages = Media {
            card: Some(card),
            ..pages.clone()
        };
        assert_eq!(
            with_pages.image_urls().collect::<Vec<_>>(),
            [PHOTO, COVER, PHOTO]
        );
        assert_eq!(pages.images.len(), 2);
        assert!(
            pages
                .images
                .iter()
                .all(|page| page.kind == ImageKind::Page && page.width == Some(1364))
        );
        assert_eq!(pages.card.unwrap().title, "Ramez Khalifa - CV");
    }

    #[test]
    fn reads_a_comments_media_from_the_post_it_was_on() {
        let item = json!({
            "commentary": "Congrats!",
            "post": { "postImages": [{ "url": PHOTO }] },
        });

        let media = read(&item.to_string(), Kind::Comment, NOW);

        assert_eq!(media.images.len(), 1);
        assert_eq!(read(&item.to_string(), Kind::Post, NOW), Media::default());
    }

    #[test]
    fn adds_the_media_of_the_post_it_quotes_after_its_own() {
        let item = json!({
            "postImages": [{ "url": PHOTO }],
            "repost": {
                "postImages": [{ "url": COVER }],
                "article": { "title": "Their article", "link": "https://example.com" },
            },
        });

        let media = read_post(&item);

        let urls: Vec<&str> = media
            .images
            .iter()
            .map(|image| image.url.as_str())
            .collect();
        assert_eq!(urls, [PHOTO, COVER]);
        assert_eq!(media.card.unwrap().title, "Their article");
    }

    #[test]
    fn leaves_out_images_whose_links_expired() {
        let item = json!({
            "postImages": [{ "url": PHOTO }],
            "article": { "title": "A link", "image": { "url": PHOTO } },
        });

        let media = read(&item.to_string(), Kind::Post, 1_793_232_000_000);

        assert!(media.images.is_empty());
        let card = media.card.unwrap();
        assert_eq!((card.title.as_str(), card.image), ("A link", None));
    }

    #[test]
    fn loses_only_a_field_in_an_unexpected_shape() {
        let item = json!({
            "postImages": "not a list",
            "postVideo": { "thumbnailUrl": COVER },
            "article": { "title": "  " },
        });

        let media = read_post(&item);

        assert_eq!(media.images.len(), 1);
        assert_eq!(media.card, None);
        assert_eq!(read("not json", Kind::Post, NOW), Media::default());
    }

    #[test]
    fn knows_when_a_link_expires() {
        let link = "https://media.licdn.com/dms/image/v2/a/0?e=1793232000&v=beta";

        assert!(fresh(link, 1_793_231_999_000));
        assert!(!fresh(link, 1_793_232_000_000));
        assert!(fresh("https://media.licdn.com/dms/image/v2/a/0", i64::MAX));
        assert!(fresh("not a link", NOW));
    }
}
